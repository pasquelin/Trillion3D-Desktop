# Workspace tools

Three tools help you work on the engine's own workspace: `cargo xtask`, the commands of the
domain `dev` (it times builds, checks the crate graph, the maths crate, the benches and the
rules of the project, and writes the generated documents), `conformity-check`, the check of
the rules of the project as a program of its own, and `tools/check.sh`, which runs every check
of the workspace in one go.

| Command | What it is for |
|---------|----------------|
| `dev.build_time.measure` | time a build of the workspace, four ways, and answer a JSON result |
| `dev.build_time.run_series` | run one measure alone on a quiet machine, and write it with the conditions it ran in |
| `dev.bench.check` | check the projects of `bench/`, outside the workspace |
| `dev.bench.run` | run one bench of `bench/` with the settings of its machine side resolved from the project file and the call |
| `dev.crate_graph.check` | check the rules the crates keep between them: layers and cycles, modules and domains, features tied to a platform, refused dependencies, the graph of each game, one stable compiler |
| `dev.features.list` | give the features a system may turn on, for the steps that build with every feature |
| `dev.target.check` | compile crates for the phone and web targets |
| `dev.math_api.check` | check that no public signature of the maths crate names a library it wraps |
| `dev.math_usage.measure` | read which public elements of the maths crate each crate of the engine names |
| `dev.notification_bundle.create` | macOS: put the editor in a small application bundle signed on this machine, so that the system shows its notifications |
| `dev.notification_bundle.clear` | macOS: remove that bundle |
| `dev.hardcoded.check` | check that the code of the engine, of the tooling, of the examples and of the benches holds no value of behaviour written as a literal |
| `dev.settings_coverage.check` | check the coverage of the settings, and write its dated report |
| `dev.build_settings.check` | run the tests of each crate that reads a numeric build setting with its build settings at their least value, then at their most |
| `dev.bare_graph.check` | check that a package built without its default features links none of the packages refused |
| `dev.shipped_build.check` | check that no shipped program holds a test or an aid of the tests, the test pattern excepted |
| `dev.test_shaders.generate` | seal the test shaders: compile them with `slangc`, sign their table with the key of development of the machine, write their package |
| `dev.check.run` | run steps of `tools/check.sh` and answer one entry per step |
| `dev.changed_crates.list` | list the crates a change concerns, for the check of a lot, `tools/check.sh --lot` |
| `dev.ignored_test.run` | run one ignored test alone, and fail unless it ran |
| `dev.crate_skeleton.create` | make the crates of `tools/crates.tsv` that do not exist yet, empty |
| `dev.conformity.check` | check the rules of the project: provenance, languages, documentation, structure, validation gate, vocabulary, clean code |
| `dev.crate_map.generate` | write the map of the crates, `docs/regles/16-decoupage-en-crates.md`, from `tools/crates.tsv` |
| `dev.setting.describe` | give the schema of the settings of the tooling, or its fingerprint |
| `dev.setting.list` | list the settings of the tooling, a page at a time, each with its value and where it comes from |
| `dev.setting.source.list` | give each source of a value of a setting of the tooling, and the one that wins |
| `dev.setting.set` | write one value of the tooling in `settings/project.toml`, keeping its comments and its order |
| `dev.setting.clear` | remove values of the tooling from `settings/project.toml` |
| `dev.setting.save` | write several values of the tooling in `settings/project.toml` at once |
| `dev.setting.schema.generate` | write the schema of the settings of the tooling in the repository, for the editors of TOML |
| `conformity-check` | the same check of the rules as `dev.conformity.check`, as a program that runs without Cargo |
| `tools/check.sh` | run every check of the workspace: format, lints, tests, documentation, rules, licences, crate graph, maths interface, hard-coded values, coverage of the settings, parity of the commands, release build, nothing of the tests in a shipped program |

Run every command from the root of the workspace.

## `cargo xtask`

`xtask` is a Rust crate of the workspace. It declares its commands with the command registry
of the engine (`t3dd_command`), like any module, in the domain `dev`, and takes the machine
side of the benches from `bench-runner` (`bench/shared`). Neither is built by a plain
`cargo build`, so they never take part in the build they time. The tool `t3dd` lists the
same commands, from the catalogue the tool writes.

```
cargo xtask catalog
cargo xtask call <name> [--args '<json>' | --arg <argument> <value>...] [--dry-run] [--result-text <field>]
cargo xtask help
```

| Entry point | What it does |
|-------------|--------------|
| `catalog` | writes the catalogue of the commands on standard output: format `t3dd.catalog.v1`, each command with its class, the JSON schema of its arguments and of its result, its examples, its error codes. The format is described by the JSON schema `crates/t3dd_command/schema/catalog-v1.schema.json` |
| `call <name>` | runs one command. Its arguments are one JSON object, given with `--args` (none: every argument takes its default), or value by value, `--arg <argument> <value>`, repeated for each item of a list: the tool forms the JSON as the schema of each argument says (a whole number, `true` or `false`, a text), so that a script passes values and never writes JSON; a value its schema refuses is said before the call (status `2`), and the two ways at once are refused. It writes its envelope on standard output, on one line, or indented over several past 32 KiB (`gh run view --log` drops what follows a line of 64 KiB), format `t3dd.result.v1`: `status`, `result`, `error` (`code`, `message`, `details`). What the command says while it runs goes to standard error: lines of progress, and its events, one line each |
| `call <name> --result-text <field>` | the same, but writes only the text of one field of the result, for a script that passes it on (`tools/check.sh` reads `argument` of `dev.features.list` this way). A field the result of the command does not declare as text is refused (status `2`) before the command runs. When the command does not end well, nothing goes to standard output: its envelope goes to standard error, where a person reads it |
| `call <name> --dry-run` | answers what the call would do, its plan, and changes nothing; a command that only reads answers as without it. Refused (status `2`) with `--result-text`, and when given twice |
| `help` (or `--help`, `-h`) | lists the commands with their class and their summary |

Every command runs without interaction. A command that takes a path, or any argument a
replayed command may hold one in, refuses one that still holds the label `<home>` (see
[Replay a measure](#replay-a-measure)). A command that does not end well also writes
`error: <name>: <message>` on standard error, whatever its envelope says. The dry run of a
command (its plan, run before it or in its place) refuses, with the same status, what its call
refuses.

| Exit status | Meaning |
|-------------|---------|
| `0` | the command ran: `done`, or `unchanged` |
| `1` | the command ran and failed; the error has the code of the domain `dev` that says why (`dev.crate_graph.violations`, `dev.build_time.measure_failed`…). What fails before the work of the command (the folder the tool runs in cannot be read, or is in no git repository) has the code `command.internal` |
| `2` | not understood: an unknown command (`command.unknown_command`), arguments that cannot be read or that ask what cannot be (`command.invalid_arguments`; a measure: see [When a measure refuses to run](#when-a-measure-refuses-to-run)) |
| `3` | refused (`command.unavailable`): the reason is in `details.reason` of the error (a series, see [Run a series](#run-a-series-devbuild_timerun_series); a measure whose build directory another measure holds; a target not installed) |

The benches of `bench/` exit with the same statuses.

### Events

A long command says how it goes as events, which `call` writes on standard error, one line
each, `<topic> <field>=<value>…`:

| Topic | Fields | When |
|-------|--------|------|
| `dev.build_time.trial_done` | `trial`, `trials`, `microseconds` | a timed build passed its check |
| `dev.bench.waiting` | `waited_seconds`, `load_percent`, `limit_percent` | a series waits for a quiet machine |
| `dev.bench.project_done` | `project`, `projects`, `verdict` (0 verified, 1 not verified, 2 failed) | a project of `bench/` was checked |
| `dev.bench.started` | `trial` (1 a trial, 0 a measure) | a bench run saw the machine free: the bench is built and runs |
| `dev.bench.ended` | `status` (the exit status of the bench, read unsigned on 32 bits: a negative status of Windows, such as an exception, is its unsigned value; 18446744073709551615 when a signal stopped it; 18446744073709551614 when its end is not known: Cargo did not start, its output could not be read or passed on, or it could not be waited for) | the run of a bench ended, however it ended: every `dev.bench.started` has its `dev.bench.ended` |
| `dev.check.step_done` | `step`, `steps` (the steps of the run, the default ones counted when none is named), `passed` (1 or 0), `milliseconds` | a step of `tools/check.sh` ended |
| `dev.test_shaders.sealed` | `artifacts` (the artifacts of the package), `resealed` (1 made again, 0 kept as it was or nothing compiled), `slangc_year`, `slangc_release`, `slangc_patch` (the first three numbers of the version of `slangc`, 0 when it did not run or has none), `skipped` (0 the package is made, 1 the system has no Metal, 2 `slangc` was not found) | `dev.test_shaders.generate` sealed the test shaders, or said why it compiled nothing |
| `dev.settings_coverage.step_done` | `point` (1 the test, 2 the games, 3 the constants of settings, 4 the report), `points` (the number of the points, 4), `passed` (1 passed, 0 failed, 2 not run: the point of the games, until a game is read; the point of the report, when the call writes none) | a point of the coverage of the settings ended |

## The settings of the tooling

What a command of the tooling may be told to do differently is a setting, declared with the
settings registry of the engine, in the domain `dev`, one value for the whole repository. Each
call reads its settings again, from three sources, the later over the earlier:

1. the declared default;
2. the project: the file `settings/project.toml` at the root of the repository, versioned and
   reviewed like the code, when it exists;
3. the session: the arguments of the call that name the setting.

The steps of `tools/check.sh` and the CI read the value of the project, and pass an argument
for a setting only where the step itself is the rule: `settings-coverage` writes no report,
`build-time-tool` asks one trial per measure. Any other argument is for a
trial by hand. A value the setting refuses (out of its
bounds, of another type, from a source it does not take) is refused as an argument (status
`2`, `command.invalid_arguments`, the setting named); a project file that does not read, or an
entry of it refused (a name no setting has, among them), fails the command
(`dev.settings.project_file_invalid`, status `1`), with the line.

```
format = "t3dd.settings.v1"

[values]
"dev.hardcoded.allowed_literals" = [0, 1, 2]
"dev.check.shell" = "/usr/local/bin/bash"
```

| Setting | What it says | Default | Bounds | Sources |
|---------|--------------|---------|--------|---------|
| `dev.hardcoded.allowed_literals` | the literals `dev.hardcoded.check` admits anywhere | `[0, 1]` | `0` to `16` items, each `-9007199254740991` to `9007199254740991` | project, session |
| `dev.hardcoded.paths` | the code `dev.hardcoded.check` reads | `["crates/*/src","xtask/src","tools/*/src","examples/*/src","bench/*/src","bench/*/*/src"]` | `1` to `256` items | project, session |
| `dev.hardcoded.excluded_paths` | the folders or files `dev.hardcoded.check` leaves out of its paths, each named whole and present: the fourteen preparatory benches | `["bench/prep-commandes-common","bench/prep-commandes-compilation","bench/prep-commandes-mcp-liste","bench/prep-commandes-recherche","bench/prep-commandes-reveil","bench/prep-commandes-socket","bench/prep-frame-attente","bench/prep-maths","bench/prep-memoire","bench/prep-pistes","bench/prep-reglages-formats","bench/prep-reglages-lecture","bench/prep-scene-formats","bench/prep-temps-rationnel"]` | `0` to `256` items | project, session |
| `dev.hardcoded.threads` | the threads of `dev.hardcoded.check`, of the reading of the files borrowed by `dev.build_settings.check`, and of the reading of the sources by `dev.crate_graph.check`, which takes the project's value only (it reads no session value), `0` for one per core, never more than the cores | `0` | `0` to `4294967295` | project, session |
| `dev.settings_coverage.report_dir` | the folder of the report of `dev.settings_coverage.check` | `bench/resultats/brut/settings-coverage/<date>/` | `1` to `4096` characters | project, session |
| `dev.settings_coverage.write_report` | whether `dev.settings_coverage.check` writes its dated report; its result holds what the report holds, written or not | `true` | — | project, session |
| `dev.settings_coverage.game_wait_ms` | the longest wait, in milliseconds, for a game `dev.settings_coverage.check` launched to answer the tool `t3dd`: past it, the point of the games fails, the game stopped and its folders removed. Never `0`, which would give a game up before it starts | `60000` | `1` to `4294967295` | project, session |
| `dev.settings_coverage.game_look_ms` | the pause, in milliseconds, between two calls of the tool to a game `dev.settings_coverage.check` launched that does not answer yet: how late its first answer is read. Never `0`, which would call without a pause | `100` | `1` to `4294967295` | project, session |
| `dev.shipped_build.target_dir` | the build directory of the analysis of `dev.shipped_build.check`, relative to the target directory of the workspace and under it: folder names only, never `..` nor an absolute path; apart from the build of the step `release` | `shipped-check` | `1` to `4096` characters | project |
| `dev.test_shaders.sources` | the sources of the test shaders `dev.test_shaders.generate` seals, relative to the root of the repository: each a folder, whose `.slang` files are read, or one `.slang` file; a path where nothing lies gives no source | `["crates/t3dd_metal_bridge/tests/shaders", "crates/t3dd_gpu_kernels/tests/shaders", "crates/t3dd_screen_pass/tests/shaders", "crates/t3dd_renderer/tests/shaders"]` | `1` to `16` items | project, session |
| `dev.test_shaders.target_dir` | the folder of the sealed package, relative to the target directory Cargo gives and under it (`CARGO_TARGET_DIR`, `--target-dir` and `build.target-dir` followed): folder names only, never `..` nor an absolute path; `cargo clean` removes it | `t3dd-test-shaders` | `1` to `4096` characters | project, session |
| `dev.test_shaders.slangc` | the path of `slangc`; empty: the variable `T3DD_SLANGC`; either read from the root of the repository when it is relative; neither: the first `slangc` of the `PATH`; a path named that is not a file fails the command | `""` | `0` to `4096` characters | project, session |
| `dev.crate_graph.game_workspaces` | the games whose graph `dev.crate_graph.check` reads, and the games of `dev.settings_coverage.check`; a merge never takes a value typed for one call | `["examples/p1-simulation"]` | `0` to `64` items | project |
| `dev.build_time.cargo_color` | the color of the timed builds | `never` | — | project, session |
| `dev.build_time.results_dir` | the folder of the files of a series | `bench/resultats/brut/temps-de-build/<date>/` | `1` to `4096` characters | project, session |
| `dev.build_time.trial_timeout_seconds` | the longest time of a timed build, `0` for none | `0` | `0` to `4294967295` | project, session |
| `dev.build_time.stop_reads` | how many times the stop of a timed build past its longest time (`dev.build_time.trial_timeout_seconds`) tries each reading of the list of the processes before it gives that reading up, a pause of `dev.build_time.stop_read_pause_ms` between two tries: a reading that fails is tried again; when every try fails, the processes the freeze reached are ended as they are, their numbers held. On Windows, it also bounds the launches of `taskkill` that could not be made, with the same pause. Never `0`, which would read nothing. Read by the tool alone | `3` | `1` to `4294967295` | project |
| `dev.build_time.stop_read_pause_ms` | the pause, in milliseconds, between two tries of a reading of the processes by the stop of a timed build (`dev.build_time.stop_reads`): the time for a refusal of the system to pass. `0`: tried again at once. Read by the tool alone | `1000` | `0` to `4294967295` | project |
| `dev.build_time.stop_rounds` | how many rounds the stop of a timed build makes at most on Windows, which cannot freeze a process: each round reads the processes and ends what descends from the build that was not ended yet, until a reading shows nothing new. Never `0`, which would end nothing. Read by the tool alone | `5` | `1` to `4294967295` | project |
| `dev.build_time.frozen_poll_ms` | the pause, in milliseconds, between two looks at a timed build the system answers for as frozen rather than ended, while the tool waits for its end without taking it back (macOS answers so for a build the stop of a build past its limit froze): how late the end of that build is seen. Never `0`, which would look without a pause. Read by the tool alone | `50` | `1` to `4294967295` | project |
| `dev.build_time.trials` | the timed builds of a measure | `5` | `1` to `4294967295` | project, session |
| `dev.build_time.failed_log_lines` | the lines of its log the error of a failed build shows | `20` | `0` to `4294967295` | project |
| `dev.build_time.log_read_chunk_bytes` | the pieces in which the end of a log is read: a cost, never a result | `8192` | `1` to `4294967295` | project |
| `dev.bench.cooldown_seconds` | the pause for the chip to cool after the builds of a bench, before its wait. A bench run by [`dev.bench.run`](#run-a-bench-devbenchrun) is given it by its variable of the machine side, `T3DD_BENCH_COOLDOWN_SECONDS`; a bench run by hand reads only that variable. Not read by a series | `60` | `0` to `4294967295` | project, session |
| `dev.bench.clock_step_changes` | the changes of the clock a bench reads for its step, in every process of a run: read by the measured programs of `prep-memoire`, `prep-pistes` and `prep-temps-rationnel`, by the probe of the benches of the commands, and as the default of their own count by `prep-frame-attente` and `prep-reglages-lecture`. A bench run by [`dev.bench.run`](#run-a-bench-devbenchrun) is given it by its variable of the machine side, `T3DD_BENCH_CLOCK_STEP_CHANGES`; a bench run by hand reads only that variable. Never read by a series | `1000` | `1` to `1000000` | project, session |
| `dev.bench.noise_iqr_permille` | the factor of the noise rule of every verdict a bench gives, in thousandths of the larger interquartile range of the two values: a gap is read only past it; read once by each process of a bench, and written in the rule of each result. A bench run by [`dev.bench.run`](#run-a-bench-devbenchrun) is given it by its variable of the machine side, `T3DD_BENCH_NOISE_IQR_PERMILLE`; a bench run by hand reads only that variable. Never read by a series | `2000` | `1` to `100000` | project, session |
| `dev.bench.read_after_end_ms` | how long `dev.bench.run` still reads the error stream of a bench once everything the bench wrote before its end was read, whatever this grace: what a program the bench left running writes then, until it lets the stream go; such a program never holds the run longer. `0`: the run answers as soon as what the bench wrote is read. Read by the tool alone | `1000` | `0` to `4294967295` | project |
| `dev.bench.end_look_ms` | how often `dev.bench.run` looks whether the bench ended while its error stream says nothing: how late the end of a bench whose stream a program it left running still holds is seen, before the grace of `dev.bench.read_after_end_ms`. Never `0`, which would look without a pause. Read by the tool alone | `100` | `1` to `4294967295` | project |
| `dev.bench.end_mark_wait_ms` | the longest `dev.bench.run` waits, once the bench was seen ended, for the mark it then writes on the error stream of the bench, behind everything the bench wrote: only the bound of a defect, a system that did not keep the mark whole among the writes of a program the bench left running. Past it, the run goes on to the grace of `dev.bench.read_after_end_ms` and warns that the last lines of the bench may be missing. Never `0`, which would give up the mark before the thread that reads the stream can read it. Read by the tool alone | `60000` | `1` to `4294967295` | project |
| `dev.bench.*` | the other settings of the machine side of a series and of the benches (see [Run a series](#run-a-series-devbuild_timerun_series) and [Run a bench](#run-a-bench-devbenchrun)) | those of the benches | those of the benches | project, session |
| `dev.conformity.threads` | the threads of `dev.conformity.check`, `0` for one per core, never more than the cores | `0` | `0` to `4294967295` | project, session |
| `dev.conformity.files_per_batch` | the files a thread of `dev.conformity.check` takes at a time: how the work is shared, never what the check finds | `8` | `1` to `4294967295` | project, session |
| `dev.conformity.header_stem_chars` | the letters, digits or `_` a name needs before `.h` for the documentation section to read it as the name of a C header | `3` | `0` to `4294967295` | session |
| `dev.check.shell` | the bash that runs `tools/check.sh` | `auto` | `1` to `4096` characters | project, session |
| `dev.check.tail_lines` | the last lines of each step `dev.check.run` keeps | `20` | `0` to `4294967295` | project, session |
| `dev.changed_crates.base_branch` | the branch `dev.changed_crates.list` reads a change from when the call names no base: what differs between the last commit this branch and `HEAD` share and the working tree | `develop` | `1` to `4096` characters | project, session |
| `dev.changed_crates.common_paths` | the paths common to every crate, each a file or a folder named whole: a change to one of them needs the full check before develop, which the check of a lot says. A path absent today stays, so that the file a lot adds is common at once | `["Cargo.toml","Cargo.lock","deny.toml",".cargo",".config",".gitattributes",".github",".gitignore","tools","xtask","rust-toolchain","rust-toolchain.toml","rustfmt.toml",".rustfmt.toml","clippy.toml",".clippy.toml"]` | `1` to `256` items | project, session |
| `dev.changed_crates.read_by` | the files outside a crate that the tests of a crate read at run time, each entry `<path> <member>`: a change under the path, or matching it when it holds a `*` (`*` within a part, `**` for any number of parts), touches that member too, and no crate that depends on it. A file the tests of a crate read through another crate, which embeds it, is listed too. What a crate compiles or embeds from elsewhere by a literal path is read in its code, never listed here; a member that no longer exists is refused | `["docs/help/en/settings/settings.md t3dd_settings","**/settings/**/*.toml t3dd_settings","**/settings/**/*.json t3dd_settings","crates/t3dd_engine/src t3dd_frame","examples/p1-simulation/src t3dd_frame","tools/crates.tsv conformity-check","docs/regles/16-decoupage-en-crates.md conformity-check","tools xtask","docs/help/en/tools/workspace-tools.md xtask","crates/t3dd_command/data xtask","crates/t3dd_command/data/synonyms_of_the_editor.tsv t3dd_editor"]` | `0` to `256` items | project, session |
| `dev.changed_crates.document_paths` | the paths of the documents, each a file or a folder named whole: a change whose every file lies under them, none embedded nor read by a crate, compiles nothing, and the check of a lot runs the conformity alone | `["docs", ".claude/agents", ".claude/commands", "AGENTS.md", "CLAUDE.md", "README.md"]` | `0` to `256` items | project, session |

`<date>` in a folder stands for the date of the call, in UTC, so that each call writes a folder
of its own. `dev.bench.load_limit_percent` takes `auto`, in any source, for its rule. The
program `conformity-check` does not read the project file: it depends on nothing of the engine;
give it `--threads`.

## Read and write the settings of the tooling: `dev.setting.*`

The settings of the tooling are read and written by commands of the tool itself, with the same
arguments and the same answers as the commands `setting.*` of the engine: the same functions
answer both. A value written takes effect at the next call of the command that reads it.

```
cargo xtask call dev.setting.list
cargo xtask call dev.setting.set --args '{"name": "dev.check.tail_lines", "value": "40"}'
cargo xtask call dev.setting.set --args '{"name": "dev.check.tail_lines", "value": "40"}' --dry-run
```

| Command | Arguments | What it answers |
|---------|-----------|-----------------|
| `dev.setting.describe` | `format` (`index`, the default, or `full`), `fingerprint_only` | the JSON schema (2020-12) of the settings of the tooling and its fingerprint, as `setting.get_schema` answers it |
| `dev.setting.list` | `prefix`, `module`, `group`, `changed_only`, `pending_only`, `winning_source`, `cursor`, `limit` | a page of rows, each with its value and its source (`default`, `project` or `session`), and `next`, the cursor of the next page; without `limit`, a page holds up to 100 rows, every setting of the tooling. `pending_only` always answers an empty page: the tool reloads nothing |
| `dev.setting.source.list` | `name` | every source that gives the setting a value, the one that wins, and what would come back without it |
| `dev.setting.set` | `name`, `value` | the files written, the number of settings whose line changed, the state of each value read back; `unchanged` when the file holds the value already |
| `dev.setting.clear` | `names`, `prefix` or `all` | the same; it speaks only of the settings the file held |
| `dev.setting.save` | `values`, a list of `{name, value}` | the same, for every value in one write of the file and one kept copy; a name given twice is refused (status `2`, the name in `details.name`); no value answers `unchanged` |
| `dev.setting.schema.generate` | `path` (by default `.t3dd/schema/settings.schema.json`), a path of the repository judged as `setting.schema.generate` judges it (relative, folders separated by `/` alone, none empty nor `.` nor `..`, 4 096 bytes at most) | the file written and the fingerprint of the schema; `unchanged` when the file holds it already. The schema is that of the settings as declared: a `settings/project.toml` that does not read never stops it |

**Where a value is written.** Only in `settings/project.toml` at the root of the repository,
the file every command of the tooling reads: never in the file for all your projects, nor in a
file of the player. A value is judged before anything is written, as `setting.project.set`
judges it, with its code and its message: an unknown name, a value out of its bounds, a setting
the project file may not give (such as `dev.conformity.header_stem_chars`, given by the session
alone). The line written keeps its place and the comment at its end; a new value goes at the
end of `[values]`; a value removed goes with the comment above it; every other line, comment
and blank line is kept. The file is read back after the write: an entry the settings refuse there
is said in `refused`; when it is an entry the call wrote and the registry refused it, the call
fails with `setting.written_not_applied`, the line kept in the file, as `setting.project.set`
answers. A file the tool makes starts with the line `#:schema` that names the
schema at `.t3dd/schema/settings.schema.json`, so that an editor of TOML colours, completes and
checks it once `dev.setting.schema.generate` wrote it there; write that schema again after a
change of the settings of the tooling.

**The former versions.** Each write keeps the version it replaces, in the reserve of the
tooling: `t3dd/tooling-backup` under your folder of data (`~/Library/Application Support` on
macOS, `%LOCALAPPDATA%` on Windows, `$XDG_DATA_HOME` or `~/.local/share` on Linux), apart from the
copies the engine keeps of your projects. The tool has no command that puts one back: copy the file
yourself. A write cut short leaves a record there and is
finished or undone at the next write. Without a folder of data, `dev.setting.set`, `.clear`,
`.save` and `.schema.generate`, and their dry runs, answer `persist.no_data_dir` first (the
reason in `details.reason`): before a value or a path is judged and before anything is read.
Only `dev.setting.save` judges its list before: a name given twice is refused, and
`{"values": []}` writes nothing and answers `unchanged`. The tool keeps the
defaults of the engine for how it writes: 5 former versions kept per file
(`persist.backups_kept`), every write synced to the disk (`persist.sync`, `full`), 4 attempts to
take the lock of a temporary file (`persist.lock_attempts`); the tool does not declare these
settings, so they are not changed here.

**A dry run.** `--dry-run` on `dev.setting.set`, `.clear` and `.save` answers the plan of the
engine for the same write: the line that would be written or removed, what the value would not
change because a stronger source or another setting of its set wins, and the settings marked
`admin` it touches. A value refused is refused by the dry run too. Nothing is written.

**Outside a repository**, every command fails with `dev.settings.project_file_invalid`, which
says why; the writes say it after `persist.no_data_dir`. When the root of the repository cannot
be read (the current folder unread, git absent or refusing the repository), it fails with
`command.internal`, with the reason. The root is that of the folder the tool runs in: the
variables `GIT_DIR` and `GIT_WORK_TREE` are ignored, as by every git command of the tooling. It
is read only by the first command that needs it: `cargo xtask catalog` and `cargo xtask help`
never read it.

The page « Development » of the window of the settings of the editor uses these same commands.

## Time a build: `dev.build_time.measure`

`dev.build_time.measure` runs `cargo build` several times on a copy of the workspace and
reports the median time. It never builds in your working tree.

### The four measures

| Measure | What each trial times |
|---------|-----------------------|
| `cold` | a build that starts from an empty build directory |
| `incremental` | a build after a one-line change in a leaf crate |
| `no_change` | a build right after a build, with nothing changed |
| `fresh_tree` | the first build of a working tree just made, at a path of its own, after an untimed preparation chosen by `seed` |

The argument `mode` names the measure with an underscore; the result and the folders of a
measure write it as before, with a hyphen (`no-change`, `fresh-tree`).

```
cargo xtask call dev.build_time.measure --args '{"mode": "cold"}'
cargo xtask call dev.build_time.measure --args '{"mode": "incremental"}'
cargo xtask call dev.build_time.measure --args '{"mode": "no_change"}'
cargo xtask call dev.build_time.measure --args '{"mode": "fresh_tree", "seed": "none"}'
```

The result is in the envelope, in `result.result`, the JSON text of the result. To keep the
envelope in a file, redirect standard output.

### Arguments

| Argument | Meaning | Default |
|----------|---------|---------|
| `mode` | the measure: `cold`, `incremental`, `no_change` or `fresh_tree` | required |
| `trials` | number of timed builds, a whole number (the setting `dev.build_time.trials`) | that of the setting |
| `profile` | Cargo profile of the measured build | `dev` |
| `modified_crate` | crate changed before each trial; `incremental` only | the leaf on top of the crate graph, read at each measure (see below) |
| `allow_dependents` | accept a modified crate that other crates depend on; `incremental` only | `false` |
| `seed` | what prepares each tree of `fresh_tree`, untimed: `none`, nothing; `clone:<DIR>`, the build directory `<DIR>` of a tree already built, cloned into the new tree; or `wrapper`, a compiler wrapper with a cache, which the priming build fills (give it in `cargo_args`: `["--config", "build.rustc-wrapper=\"<program>\""]`, the value a text of TOML, between quotes). `fresh_tree` only | `none` |
| `cargo_color` | the color Cargo writes the timed builds in: `never`, `always` or `auto` (the setting `dev.build_time.cargo_color`) | that of the setting |
| `trial_timeout_seconds` | longest time of a timed build; a build past it is stopped, with what it started, and the measure fails: a build stopped gives no figure. `0` for none (the setting `dev.build_time.trial_timeout_seconds`) | that of the setting |
| `build_dir` | where the measure copies and builds the workspace | `<target directory>/xtask/build-time` |
| `keep_build_dir` | keep the directory of the measure when it ends | `false` |
| `cargo_args` | more arguments for the measured `cargo build`, a list of words | none |

Notes on the arguments:

- An argument the command does not take is refused, and so is a value of the wrong type.
- `trials`, `cargo_color` and `trial_timeout_seconds` are settings: left out, each takes the value of
  the project file, or its default (see
  [The settings of the tooling](#the-settings-of-the-tooling)).
- A text may not be empty.
- `modified_crate` and `allow_dependents` are refused but with `incremental`, `seed` but
  with `fresh_tree`.
- Left out, `modified_crate` is read by the measure from the crate graph of the workspace
  it measures, never written down: of the default members of that workspace (in this
  repository, `crates/*`) on which no crate depends (test-only dependencies aside) and that
  have a library or a binary to hold the probe function, the one that depends, directly or
  not, on the most crates; the first by name between equals. The result and its replay
  command name the crate the measure modified. A workspace where every such crate has a
  dependent is refused: name the crate. With `cargo_args`, the crate must be named: the leaf
  is read for a plain `cargo build` only, and the command refuses from its arguments alone,
  its dry run too.
- `--color` is refused in `cargo_args`: the measure sets the color of the timed builds, with
  `cargo_color`, so that the color of your terminal or of the CI never changes what is
  timed.
- A path that contains the label `<home>` is refused. See
  [Replay a measure](#replay-a-measure).

```
cargo xtask call dev.build_time.measure --args '{"mode": "cold", "trials": 3, "cargo_args": ["--locked"]}'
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
   `fresh/<trial>/`, and prepares it as `seed` says. Only the `cargo build` itself is on
   the clock. A `fresh-tree` tree is deleted after its trial.
7. After each trial it checks what the build compiled, untimed. See
   [What is checked after each trial](#what-is-checked-after-each-trial).
8. It reads the thermal state of the machine before the first trial and after the last.
9. It answers the result, then deletes its directory unless `keep_build_dir` is set.

The measured build is the one you would type, pointed at the copy:

```
cargo build --profile <profile> --manifest-path <copy>/Cargo.toml --target-dir <target> --config build.build-dir="<target>" --color <color> <your cargo arguments>
```

It runs from the workspace root, so Cargo reads the same configuration it reads for your
own builds. Cargo is not asked for machine-readable messages during a trial, since they
would cost time.

Progress goes to standard error, one line per step, and each trial is announced with its
time when it passes its check, and as the event `dev.build_time.trial_done`.

A trial that waited for another Cargo (one that held the cache of the packages, or the build
directory) holds that wait in its time: the tool warns, and the trial says it in the result,
`waited_for_another_cargo`. Do not publish such a figure: measure again with no other Cargo
running.

### What is checked after each trial

A trial must have done the work its measure is about. The tool tells what a build
compiled from the files Cargo rewrote for each unit.

| Measure | A trial passes when |
|---------|---------------------|
| `cold` | every unit of the priming build was compiled |
| `no-change` | no unit was compiled |
| `incremental` | the modified crate was compiled, and nothing else, except the crates that depend on it when `allow_dependents` is set |
| `fresh_tree` | with the seed `none`, every package of the priming build was compiled. With another seed, any work passes: the trial says which packages it compiled |

A trial that does other work stops the measure and names the units. Nothing is published
from it. For `fresh-tree`, what a trial compiled is read from its log, the packages Cargo
says it compiles: the tree of a trial is new, and its files have no earlier version to
compare.

### When a measure refuses to run

A measure stops and tells you what to do. These refusals come from its arguments, and exit
with status `2` (`command.invalid_arguments`), for a measure alone as for a series; another
measure, a series or a bench running on the machine, from whatever working tree, makes it exit
with status `3` (`command.unavailable`), its reason `machine_locked` in `details.reason`; a
build directory held by another program gives the reason `build_directory_in_use`. The refusals
are:

| Refusal | What to do |
|---------|------------|
| the crate named by `modified_crate` is not a member of the workspace | name a member |
| the modified crate has dependents | name a leaf crate, or set `allow_dependents` to time the rebuild of its dependents too |
| the modified crate is not built by a plain `cargo build` | name a crate the measured build covers, or give `cargo_args` that build it |
| the modified crate has no library or binary target | name another crate |
| the priming build did not build the modified crate | change `modified_crate` or the cargo arguments |
| the priming build built nothing | fix the cargo arguments |
| the build directory holds files and no measure created it | remove it, or give another `build_dir` |
| git tracks or lists files under the build directory | give another `build_dir`: a measure deletes what it creates there |
| the build directory is in a git work tree that does not ignore what a measure writes | add a `.gitignore` that holds `*`, or empty the directory, or give another `build_dir` |
| `build_dir` is the workspace root | name a directory of its own |
| `build_dir` names a file, or goes through one, or is not text | name a directory, written as text |
| the working tree holds an entry that is not a regular file, such as a link | the copy carries regular files only |
| the seed `clone:<DIR>` names no directory | name the build directory of a tree already built |
| the seed `clone:<DIR>` holds the directory of the measure, or lies in it (`clone:target`, for example): the measure deletes that directory when it starts, and makes its trees there | name a build directory elsewhere |
| the seed `wrapper` and no compiler wrapper given | give one in `cargo_args` (`--config 'build.rustc-wrapper="<program>"'`), by `RUSTC_WRAPPER` or `CARGO_BUILD_RUSTC_WRAPPER`, or in a configuration file of Cargo |
| `cold`, or `fresh_tree` with another seed than `wrapper`, and a wrapper of the compiler given anywhere Cargo reads one (a variable, a `--config`, a configuration file and those it includes): its cache may serve what the measure says it compiles | take the wrapper away (an empty `RUSTC_WRAPPER` does), or measure it with the seed `wrapper`. `incremental` and `no_change` only warn |
| `--color` in `cargo_args` | give the color of the timed builds with `cargo_color` |
| `-q` or `--quiet` in `cargo_args`, alone or among other short options (`-vq`): it would silence the log the measure reads (the packages each build compiles, the linker); so would a `--config` that turns `term.quiet` on | leave it out |
| `--target-dir` in `cargo_args`, or a `--config` that gives `build.build-dir` | leave it out: the measure sets both, and empties the directory it builds in |
| another measure, a series or a bench holds the machine (`machine_locked`) | wait for it to end |
| another program holds the same build directory (`build_directory_in_use`) | wait for it, or give another `build_dir` |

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
  The last progress line says where they are. With `keep_build_dir`, nothing is deleted.
- When a measure succeeds, it deletes its whole directory, logs included, unless
  `keep_build_dir` is set. If the directory cannot be deleted, you get a warning and the
  result is still answered.
- The lock of the machine, the one the benches take, keeps two measures apart: a second
  measure is refused on the whole machine, whatever its `build_dir` and its working tree. A
  lock file in the build directory also keeps that directory for one measure. The system
  releases both when the process ends, however it ends.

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
  "command": "cargo xtask call dev.build_time.measure --args '{\"mode\":\"incremental\",\"trials\":5,\"profile\":\"dev\",\"modified_crate\":\"t3dd_editor\",\"allow_dependents\":false,\"cargo_color\":\"never\",\"trial_timeout_seconds\":0,\"build_dir\":\"target/xtask/build-time\",\"keep_build_dir\":false,\"cargo_args\":[]}'",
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
    "modified_crate": "t3dd_editor", "modified_file": "...",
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
| `command` | the command that asks for the same measure again, every argument spelled out, written as `cargo xtask call dev.build_time.measure --args '<json>'`. See [Replay a measure](#replay-a-measure) |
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
| `trials`, `profile` | the arguments of the same names |
| `modified_crate`, `modified_file` | the crate modified and the source file that received the probe, relative to the workspace root. **`incremental` only** |
| `modified_crate_dependents` | the members that depend on the modified crate and that the build covers. **`incremental` only** |
| `allow_dependents` | the argument of the same name. **`incremental` only** |
| `seed` | the argument of the same name, the home directory written `<home>`. **`fresh-tree` only** |
| `cargo_color` | the color of the timed builds |
| `trial_timeout_seconds` | the longest time of a timed build, `0` for none |
| `keep_build_directory` | the argument `keep_build_dir` |
| `build_directory` | the build directory, relative to the workspace root when it lies under it |
| `cargo_arguments` | the argument `cargo_args` |

Each object of `trials`:

| Field | Meaning |
|-------|---------|
| `seconds` | the time of the build, to the microsecond |
| `compiled_units` | number of units the build compiled. For `cold`, it is every unit |
| `rebuilt_units` | the labels of the units the build compiled. Not written for `cold` nor `fresh-tree`. For `no-change` it is always empty |
| `waited_for_another_cargo` | `true` when the build waited for a lock another Cargo held: the wait is in `seconds`. Written only then |
| `compiled_packages` | the packages the build compiled, as its log names them. **`fresh-tree` only**, in place of `compiled_units` and `rebuilt_units` |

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
argument, so a replay does not depend on today's defaults. The arguments are one JSON
word, quoted for a shell.

1. Copy the `command` value.
2. If it contains `<home>`, replace each one with your home directory. The tool refuses a
   path argument that still holds the label.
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
| one measure at a time | a second measure, series or bench on the machine is refused, by the lock of the machine |
| committed tree | records `tree_changes`; no warning, no refusal |

Do not publish a figure whose result does not meet them. A series
([Run a series](#run-a-series-devbuild_timerun_series)) enforces what the measure alone does not:
one bench at a time on the machine, nothing compiling, a committed tree, a quiet machine,
and it records the load and the thermal pressure before and after.

## Run a series: `dev.build_time.run_series`

A series runs one measure **alone on a quiet machine**, and writes its result with the
conditions it ran in. It is the command of the build-time bench: published figures come
from a series, never from a plain measure.

```
cargo xtask call dev.build_time.run_series --args '{"name": "moteur-cold", "mode": "cold"}'
cargo xtask call dev.build_time.run_series --args '{"name": "socle-incremental", "mode": "incremental", "modified_crate": "t3dd_base", "allow_dependents": true}'
cargo xtask call dev.build_time.run_series --args '{"name": "exemple-cold", "mode": "cold", "cargo_args": ["--package", "p0-profilage", "--features", "instrumentation"]}'
```

`name` is the name of the files of the series: a file name, without a separator; it is
required. The arguments are those of the measure, plus these:

| Argument | Meaning | Default |
|----------|---------|---------|
| `results_dir` | folder of the files of the series, relative to the folder of the call; it must be one git ignores, or outside the repository (the setting `dev.build_time.results_dir`, whose value of the project or default is relative to the root) | that of the setting |
| `trial` | a trial: it proves the series runs and is not a measure. No wait; a tree with changes and a compiler running are accepted, and listed | `false` |
| `load_limit_percent` | total load of the other programs under which the series starts, in percent of one core, as a text: a number, or `auto`, the rule on the levels of cores of the machine (the setting `dev.bench.load_limit_percent`): one core for each logical core of every level but the fastest, one core on a machine of one level. On a chip of 8 performance and 4 efficiency cores, `auto` gives 400. On the systems of Apple, the levels are read from `hw.nperflevels`. On Linux, by the type of each core where the system gives it, otherwise by steps of highest frequency (values within 10 % one level), online cores only. On Windows and elsewhere, the levels are not read: one level, so 100 | that of the setting `dev.bench.load_limit_percent` |
| `wait_limit_seconds` | longest wait for that; past it, the series starts and its result says the machine was not at rest | that of the setting `dev.bench.wait_limit_seconds` |
| `poll_seconds` | pause between two looks at the load | that of the setting `dev.bench.poll_seconds` |
| `allow_compilers` | a compiler or Cargo running does not stop the series; the result says so | that of the setting `dev.bench.allow_compilers` |
| `compilers` | programs that stop a series unless allowed, a list of names | that of the setting `dev.bench.compilers` |
| `tools` | programs that always stop a series: another bench | that of the setting `dev.bench.tools` |
| `listed_processes` | busiest programs written in the conditions | that of the setting `dev.bench.listed_processes` |
| `thermal_pressure_limit` | highest thermal pressure (0 is nominal) a machine at rest may show before and after. On macOS, the level the system publishes, 0 to 4. On Linux and Android, 1 when a thermal zone of `/sys/class/thermal` reaches the lowest of its `passive` trip points, 0 otherwise; a zone counts only when a cooling device is bound to one of its passive points at least (a file `cdev<m>_trip_point` of the zone holds the number of the point), and it is then compared to its lowest passive point, bound or not (on ARM, the first passive point starts the power regulator of Linux and has no device bound to it; the next has one). A zone with no device bound to any of its passive points, as on the package zone of Intel processors, gives thresholds of alert and is left aside. A reading that fails (on macOS, or on Linux and Android when no temperature of such a zone reads) leaves the machine not at rest. On Windows and every other system, or on Linux and Android without such a zone, the pressure is not read: the result says so in `not_read`, and the machine is not held to be busy for it | that of the setting `dev.bench.thermal_pressure_limit` |
| `same_level_percent` | how close, in percent, a value read for a core (its capacity, its highest frequency) must be to the greatest of a level to be of that level, within the bounds of the setting `dev.bench.same_level_percent`, where the system gives a value for each core rather than its level (Linux, Android): the levels the rule of the load limit reads | that of the setting `dev.bench.same_level_percent` |

These settings of the machine are the same as those of the benches (`dev.bench.<name>`),
with the same defaults; a bench outside the workspace reads them from its `T3DD_BENCH_*`
variables, which [`dev.bench.run`](#run-a-bench-devbenchrun) gives it. A series refuses those variables: give the arguments, or the values of the project
file (see [The settings of the tooling](#the-settings-of-the-tooling)). An argument left out
takes the value of the project, or the default.

What a series does, in order:

1. It reads its arguments and settings, and checks the measure as the measure checks itself
   (the modified crate, the build directory, the seed, the cargo arguments). Each of these
   stops it with status `2`, before any lock, any wait and any file written:
   - a command line or a setting it does not understand;
   - any refusal of the measure listed in
     [When a measure refuses to run](#when-a-measure-refuses-to-run) that comes from its
     arguments (a crate that is not a member, the seed `wrapper` without a wrapper, a seed
     that holds the directory of the measure, `-q` in `cargo_args`...), with the same status
     `2` as for a measure alone;
   - a `T3DD_BENCH_*` variable set in the environment: a series reads its settings from its
     arguments only. The message names the argument that replaces each one (`poll_seconds`
     for `T3DD_BENCH_POLL_SECONDS`, and so on); unset the variable.
     `T3DD_BENCH_COOLDOWN_SECONDS`, the pause after the builds of a bench, which a series
     does not make, `T3DD_BENCH_CLOCK_STEP_CHANGES`, the changes of the clock a bench reads
     for its step, which a series does not read, and `T3DD_BENCH_NOISE_IQR_PERMILLE`, the
     factor of the noise rule, which gives no verdict of a series, are left alone.
2. It refuses (status `3`) a file of the series that exists already, and a results folder
   that git sees: the measure copies the tree as git sees it, and would copy the results.
3. It takes the **lock of the machine**, shared by every bench: the file `t3dd-bench.flock`
   in the system's temporary folder (`TMPDIR` on macOS and Linux, the user's temporary
   folder on Windows). It refuses when another bench, a compiler (unless allowed) runs, or
   when the working tree has changes. Two runs exclude each other when they see the same
   temporary folder: leave `TMPDIR` as the system sets it.
4. It waits for a quiet machine, each look that makes it wait said as the event
   `dev.bench.waiting`, then refuses again what step 3 refuses. There is no pause before
   the wait: no build comes before it.
5. It reads the conditions of the machine, runs the measure in the same process, and reads
   the conditions again.
6. It reads the commit, the tree and the programs again. If something changed, the result
   is set aside.
7. It writes `<name>.json` and `<name>.log`, and answers with the path of the result, in
   `result.result` of its envelope: from the root of the repository when it lies under it,
   its personal paths hidden otherwise.

| File | What it holds |
|------|---------------|
| `<name>.json` | the result of the series: format `t3dd.bench-run.v1`. It holds the command that runs the series again (every argument and every setting of the machine spelled out; `results_dir` only when the call gave it, as it was given, `<date>` kept, so that a replay takes a folder of a new date and is never refused with `result_exists`), whether the machine was at rest and why not, what the system does not give (`not_read`: a thermal pressure not read, and on which system), the settings in force (with the levels of cores read), the conditions before and after (load, thermal pressure and how it was read, power, energy mode, busiest programs), the date in UTC (RFC 3339), and, in `result`, the result of the measure in `t3dd.build-time.v2` |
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
| `2` | arguments or a setting not understood, a refusal of the measure from its arguments, or a `T3DD_BENCH_*` variable set; always before any lock |
| `3` | refused; the reason is in `details.reason`, and ends the message: `machine_locked`, `compiler_running`, `tree_changed`, `result_exists`, `results_dir_seen_by_git`, `load_unreadable`, `build_directory_in_use` |

A series stopped by Ctrl-C gives the status of the system, and the system releases the lock.
The timed build has a group of processes of its own (a job object on Windows). A signal that stops
the series (Ctrl-C, a hang-up, a request to end) ends that group first, so Cargo and the compilers
stop too; Ctrl-Z freezes it, and resuming the series resumes it. A series ended by force
(`kill -9`) leaves its build running under Unix. A trial past `trial_timeout_seconds` is stopped
with every process it started, those whose parent already ended included, because they stay in the
group: they are read from the list of processes, frozen, then stopped together. Each process
is known by its number and its start time, read together. A process is frozen at the reading
that shows it when its parent is already frozen (its number cannot go to another program), or
else once two readings in a row show it with the same start time; the reading made just before
the end confirms the frozen ones. A process whose number now shows another start time (the
system gave the number to another program) gets no signal. A reading that fails is tried again,
up to `dev.build_time.stop_reads` times, after a pause of `dev.build_time.stop_read_pause_ms`. The
tool waits for the end of the build without taking it back, and takes it back only once the
stop is over: the number of the build stays its own during the whole stop, and a frozen build
always gets its end. Each signal goes to one process at a time, so a process counts as frozen
exactly when the signal reached it. On Windows, which cannot freeze a process,
the tree is ended by `taskkill` in rounds: each round reads the list again and ends what
appeared since, a child taken as such only when created after its parent (and, for a parent
already ended, no later than the reading that followed its end), until no new process shows, at
most `dev.build_time.stop_rounds` rounds; a `taskkill` that could not be launched is launched
again.

To publish a result, take it from its folder and commit it under `bench/resultats/P1/`.

### Measure more of the build

- **The unification of the features of the dependencies.** Give `"cargo_args":
  ["--timings"]` to the measured build: Cargo writes a report of each unit, which shows a dependency compiled
  several times with different features.
- **The `wild` linker, on Linux only.** `wild` (Apache-2.0 OR MIT) is an option, never a
  default and never in the CI. Install it yourself, then give it to the measured build in
  `cargo_args`: `--config`, `target.x86_64-unknown-linux-gnu.linker="clang"`, `--config`,
  `target.x86_64-unknown-linux-gnu.rustflags=["-C","link-arg=--ld-path=wild"]`. The
  result names the program the compiler links with (`toolchain.linker_program`, here the C
  compiler that drives `wild`) and keeps the arguments of the measured build
  (`parameters.cargo_arguments`). These series are written without being measured until a
  Linux machine runs them.
- **A cache shared between working trees.** The measure `fresh-tree` times the first build
  of a new working tree, with no seed, with a build directory cloned from a tree already
  built (the seed `clone:<dir>`), or with a compiler wrapper whose cache a first build filled
  (the seed `wrapper`, the wrapper given in `cargo_args`: `--config`,
  `build.rustc-wrapper=<program>`).
  A clone copies a link of the build directory as a link; on Windows, making one may need
  the developer mode, and the clone fails without it. This has not been run on Windows yet.

## Check the benches: `dev.bench.check`

```
cargo xtask call dev.bench.check
cargo xtask call dev.bench.check --args '{"projects": ["bench/prep-memoire"]}'
cargo xtask call dev.bench.check --arg locks_only true
```

The projects under `bench/` are outside the workspace: each has its own `[workspace]`, and
no step of the workspace reaches them. `dev.bench.check` checks each one, or those named in
`projects`. A member of a workspace of `bench/` (a folder that the `members` of the nearest
`[workspace]` above it lists, as the leaves of `prep-commandes-compilation/leaves`) is
checked with its workspace, not once more on its own: its lints are read from its manifest
and refused as a project's would be, and the refusal names the member. For each project:

1. its format (`cargo fmt --check`), and its manifest read as TOML: a manifest that is not
   TOML fails the project (`manifest: not TOML`, with the line), and nothing else of it is
   checked;
2. the lints its manifest declares, since a project outside the workspace does not inherit
   them. Refused: a `[lints.cargo]` table without `unused_dependencies = "deny"`
   (`bench-lint-missing`), and a lint of `[lints.rust]` or `[lints.clippy]` less strict than
   the same lint of the root `[workspace.lints]`, or missing (`bench-lint-weaker`). A
   refused project is not built;
3. its dependencies, read with `--locked`;
4. its lints, warnings refused in its own code, not in its path dependencies;
5. its tests;
6. for a bench of `bench/` (a folder of its own whose program runs through `bench-runner`),
   read before anything is built: the name of its package, which must be its folder's
   (`bench-name-differs`): its program bears that name, a bench refuses at its start a name
   other than its program's, and [`dev.bench.run`](#run-a-bench-devbenchrun) finds the lines
   of the bench, and builds, by the name of the folder; and its own record of how it is
   launched, which one of its sources must write exactly as the tool launches it, as a whole
   string of its code read as Rust (a comment of any kind and a documentation never count; a
   string in the body of a macro does),
   `"cargo run --locked --manifest-path bench/<name>/Cargo.toml --target-dir target/bench/<name> --"`
   (`bench-launch-differs`): the bench writes it in its result, to be replayed. A source that
   does not read, a folder that does not list or a source that does not read as Rust fails the
   project, never the whole check, whatever the order the sources are read in; a link is not
   followed;
7. its licences, with the root `deny.toml`. The maths library of Trillion3D is left out:
   it is read by a preparatory bench and never part of the engine.

A project that lacks its link to the maths library of Trillion3D (the loops of
`prep-maths`: the bench's command makes the link) has its format checked, then is reported
**not verified**. It does not count as verified and does not fail the check. Any other
failure to read the dependencies fails it.

With `locks_only`, the check reads the lock of each project alone, and builds nothing: Cargo
resolves the project again with `cargo update --workspace --locked`, which reads the index of
the registry only, downloads no package and writes nothing; offline first, then once more
with the network if that fails, since offline Cargo only knows what it already holds. A lock
that no longer matches its manifests, as when a crate of the engine a bench builds gains a
dependency, fails its project, with the command that writes it again from the root:
`cargo update --workspace --offline --manifest-path bench/<project>/Cargo.toml`. Offline,
Cargo takes the highest compatible version your cache holds, and may change an entry already
locked whose package the cache lacks: check with `git diff` on that lock that only the
missing entries changed. If another changed, or if the command fails, run it again without
`--offline`. When the reading with the network fails for another reason, as without a
network, while the offline reading finds the lock stale, the lock is said perhaps stale, with
the command, then the errors of the reading with the network: an incomplete cache can make a
fresh lock look stale offline. A project without its link to the maths library of Trillion3D
is reported not verified, as in the whole check. It needs no `cargo-deny`, and it is the
default step `bench-locks` of `tools/check.sh` and of the CI.

The result: `verified` (the projects), `unverified` and `failed` (each a `project` and a
`reason`). Each project checked is the event `dev.bench.project_done`. The command fails
(`dev.bench.projects_failed`, status `1`) when a project failed. The whole check, not
`locks_only`, needs `cargo-deny`; `tools/check.sh --cargo-deny-install` prints the command
that installs it. `bench/shared`, the machine side of the benches, is a member of the
workspace: the steps of the workspace check it.

## Run a bench: `dev.bench.run`

```
cargo xtask call dev.bench.run --args '{"bench": "prep-pistes"}'
cargo xtask call dev.bench.run --args '{"bench": "prep-pistes", "trial": true}'
cargo xtask call dev.bench.run --args '{"bench": "prep-memoire", "cooldown_seconds": 120, "clock_step_changes": 4000}'
cargo xtask call dev.bench.run --args '{"bench": "gpu-plan", "variables": ["T3DD_GPU_PLAN_HEAD=<revision>"]}'
```

A bench of `bench/` reads the settings of its machine side from its `T3DD_BENCH_*` variables.
Run by hand, it reads only them: a value of the project file does not reach it.
`dev.bench.run` gives it every one of them, each as the settings `dev.bench.*` resolve it for
the call: the default, then the project file, then the argument of the call named by the key
of the setting. The arguments:

| Argument | Meaning | Default |
|----------|---------|---------|
| `bench` | the bench: the name of its folder under `bench/`, whose program (`src/main.rs`) runs through the machine side of the benches (`bench-runner`); required. A library the benches share is refused, and so is the build-time bench, which runs by [`dev.build_time.run_series`](#run-a-series-devbuild_timerun_series) | — |
| `trial` | a trial: it proves the bench runs and is not a measure. No pause nor wait; a tree with changes and a compiler running are accepted, and listed; the result goes under `bench/resultats/brut/` | `false` |
| `output` | the file of the result, relative to the folder of the call; a value that holds `<home>`, the label a result writes for the home directory, is refused: write the home directory back | the bench's own |
| `variables` | variables of the bench's own, `NAME=value` each, given to the bench beside those of its machine side. A name is `T3DD_` then capitals, digits and `_`, so that no variable changes how the bench is built or found (`RUSTFLAGS`, `PATH`, `CARGO_*`…). Refused (status `2`): a word without `=`, an empty name, another name, a `T3DD_BENCH_*` name in any case (a setting of the machine side: the message names its argument), a value that holds a quote (`'` or `"`), a backslash or a character of control, a line break among them: the result would write it escaped in its JSON, where its personal paths could no longer be hidden, and the line of the run would not read it back as one value | none |
| `load_limit_percent`, `wait_limit_seconds`, `poll_seconds`, `allow_compilers`, `compilers`, `tools`, `listed_processes`, `thermal_pressure_limit`, `same_level_percent` | the settings of the machine side a series takes too, with the same meaning (see [Run a series](#run-a-series-devbuild_timerun_series)) | that of the setting `dev.bench.<name>` |
| `cooldown_seconds` | the pause for the chip to cool after the builds of the bench, before its wait | that of the setting `dev.bench.cooldown_seconds` |
| `clock_step_changes` | the changes of the clock the bench reads for its step | that of the setting `dev.bench.clock_step_changes` |
| `noise_iqr_permille` | the factor of the noise rule, in thousandths of the larger interquartile range | that of the setting `dev.bench.noise_iqr_permille` |

What a run does, in order:

1. It reads its arguments and settings. It stops with status `2`, before anything is built:
   - on an argument or a setting it does not understand, or out of its bounds;
   - on a `bench` that is not a bench of `bench/`: one folder name, written as the folder is
     written, capitals included (a repository without `bench/` holds none);
   - on a `T3DD_BENCH_*` variable set in the environment: the tool gives each of them, and the
     one set would have no effect. The message names the argument that replaces each one;
     unset the variable. The dry run refuses it too.
2. It refuses (status `3`, `machine_locked`) when another bench holds the lock of the machine:
   nothing is built beside a measure. It only looks at the lock: the bench takes it itself
   when it starts, and refuses then if another bench took it meanwhile. One bench at a time
   runs on the machine.
3. It builds and runs the bench from the root of the repository, as the bench writes its own
   command: `cargo run --locked --manifest-path bench/<name>/Cargo.toml --target-dir
   target/bench/<name> --`, then `--trial` and `--output <file>` when asked, with every
   `T3DD_BENCH_*` variable and the `variables` of the call in front. Its start and its end are
   the events `dev.bench.started` and `dev.bench.ended`. The bench takes the machine, pauses, waits for a quiet
   machine, measures and writes its result, as [the machine side of the benches](#run-a-series-devbuild_timerun_series)
   does for a series; its result records the settings in force. A trial takes the machine too,
   but neither pauses nor waits, and measures nothing. What the bench says goes to standard
   error, never to standard output, which holds the envelope alone; the line it was run with
   comes first, the personal paths of its variables hidden as a result hides them, the file of
   the result written from `"$HOME"` when it lies under the home directory, so that the line
   replays.
   The Cargo that builds and runs the bench, and the tool, are its launchers: they are neither
   a compiler running nor another bench for it, so `allow_compilers` is never needed for the
   run itself; it is for the other builds of the machine.
4. It answers with the line it ran, in `result.command` of its envelope, and the file of the
   result, in `result.result`, as the last line of the bench names it (`<name>: result <file>`,
   the file as a shell word, written as a replayed command writes it: from the root of the
   repository when the file lies under it, from `"$HOME"` under the home directory, through the
   variable of the temporary folder under it; otherwise absolute, its personal paths hidden,
   quoted), or with the status of the bench. The end of the bench decides: while its error
   stream says nothing, the run looks whether the bench ended every `dev.bench.end_look_ms`;
   once it was seen ended, the tool writes a mark on the stream and reads it up to the mark, so
   that everything the bench wrote before its end is given, however loaded the machine (a mark
   that does not come within `dev.bench.end_mark_wait_ms` is given up, with a warning that the
   last lines of the bench may be missing, and `result.mark_missed` is then true); past the
   mark, the stream is still read for at most `dev.bench.read_after_end_ms`, then the run
   answers, so that a program the bench left running, which holds the stream, never holds the
   run. A refusal and a usage error are said by what the bench said of itself last, from
   its last line `<name>: …` to the end of its output, over several lines when it writes several
   (the changes of a tree, before the reason); any other end (a failure, a panic, Cargo that
   could not build it) by the end of the output from the last line of the bench or the last
   head of a panic, the lines `note: …` left out. Of each, at most the last
   `dev.build_time.failed_log_lines` lines are kept (at least one).

The dry run says where the result goes: the file given in `output`; for a trial given none,
`bench/resultats/brut/<name>/<date>/trial.json`, `<date>` the date of the run; otherwise the
bench's own file under `bench/resultats/`. It says that a trial is not a measure.

| Exit status | Meaning |
|-------------|---------|
| `0` | measured, or the trial ran: the bench said where it wrote its result |
| `1` | the bench failed, or set its result aside (`dev.bench.run_failed`) |
| `2` | arguments or a setting not understood, a name that is not a bench, a `T3DD_BENCH_*` variable set, or a command line or a setting the bench itself did not understand |
| `3` | refused; the reason is in `details.reason`: `machine_locked` before the build, or the reason the bench gave at the end of the last line it said of itself, `<name>: …` (`machine_locked`, `compiler_running`, `tree_changed`, `result_exists`, `trial_in_results`, `load_unreadable`) |

Every bench reads variables of its own, each named in its fiche; give them in `variables`, or
leave them to their defaults. Three need one: `gpu-plan` (`T3DD_GPU_PLAN_HEAD`, the revision
measured), `gpu-encodage-copies` (`T3DD_GPU_COPIES_HEAD`) and `ordonnanceur`
(`T3DD_ORDONNANCEUR_PART`, the part run, and `T3DD_ORDONNANCEUR_HEAD`). A variable set in the
environment of the call reaches the bench too, but only `variables` reaches it through MCP and
UTCP.

## Check the crate graph: `dev.crate_graph.check`

```
cargo xtask call dev.crate_graph.check
```

It checks the rules the crates of the workspace keep between them:

- the engine's crates are layered and acyclic, and nothing is taken from outside the
  workspace;
- what a manifest declares about modules and the foundation, in
  `[package.metadata.t3dd]` and `[package.metadata.t3dd.module]`, the domains of commands
  among them: one owner each, and a reserved domain taken by its module only;
- the features a manifest ties to some platforms;
- no member depends on a crate the maintainer refuses, and only `t3dd_math` depends on
  the maths crates;
- every entry of `[workspace.dependencies]` is cited by a design;
- the options of the tests, `test-support` and those of `tools/hors-livre.tsv`, are asked only
  from `[dev-dependencies]`, and `test-support` turns on nothing;
- the graph of each game of the workspace;
- no Cargo configuration file replaces crates through its `paths` key;
- one stable compiler for the whole workspace.

Dependencies of every kind are looked at, normal, build and development: a test that
reaches up one layer couples two crates as surely as the library does.

The one exception to the rule of cycles is the dependency of tests of a crate on itself that turns on its option
`test-support` and nothing else, written with the crate's own name, never renamed:

```toml
[dev-dependencies]
t3dd_command = { path = ".", features = ["test-support"] }
```

It is how the crate's integration tests (`tests/`) reach the aids it shares with the tests of
other crates, and it is not a cycle. The same dependency renamed (Cargo ignores it then), or
turning on another feature, or not of tests, is a cycle.

### The option `test-support`

The aids the tests of several crates share (a constructor, a stand-in, a counter) live once, in
the crate that owns the types they make, behind an option `test-support` and the debug
assertions:

```toml
[features]
# For the tests of other crates only; a game shipped never has it.
test-support = []
```

```
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
```

Another crate asks the option from its tests only:

```toml
[dev-dependencies]
t3dd_command = { path = "../t3dd_command", features = ["test-support"] }
```

So no build shipped holds an aid, even with the option turned on by mistake, since it has no
debug assertions. The check refuses every other form: the option turned on by a declaration of
`[dependencies]` or `[build-dependencies]`, whatever its platform (`test-option-outside-tests`);
by a feature, of the crate itself (`default = ["test-support"]`) or of a dependency
(`dep/test-support`, `dep?/test-support`) (`test-option-by-feature`); and an option
`test-support` that turns on a dependency or a feature (`test-support-turns-on`). A declaration
of `[target.'cfg(…)'.dev-dependencies]` is of tests.

### The other options of the tests: `tools/hors-livre.tsv`

Other options open code for the tests only: a conformance suite, a counting allocator, a brake
that holds work on the graphics card. The list `tools/hors-livre.tsv` names them, with the
modules of aids and the programs of the tooling, and the only exceptions wanted in a build
shipped, each with its reason. One line per entry, three columns separated by tabs: its kind, its
name, its reason.

| Kind | Name | What it says |
|------|------|--------------|
| `option` | `<crate>/<option>`, or `*/<option>` for every crate | an option of the tests: only a declaration of `[dev-dependencies]` turns it on, or another option of the tests, of the same crate (`conformance = ["reference-backend"]`) or of a crate that depends on it (`reference-backend = ["t3dd_gpu/reference-backend"]`); never a declaration of `[dependencies]` or `[build-dependencies]`, nor another feature, `default` among them |
| `module` | `<crate>/<name>`, or `*/<name>` for every crate | a module of aids: a file `<name>.rs`, or a file under a folder `<name>/`, under the folder of that crate (or, for a file under no crate, such as one a build script made, of any crate), compiled into a shipped program is refused by `dev.shipped_build.check` |
| `allowed` | `<crate that asks>><crate>/<option>` | an exception: that crate may turn the option on outside the tests; today only the test pattern, shipped on purpose, drawn on the reference backend |
| `tool` | `<crate>` | a program of the tooling, never shipped |

`test-support` is always an option of the tests, whatever the list says, and the list must hold
its line, kind `option`, name `*/test-support`: a list without it is an error, never a pass.

A line that names nothing of the workspace (an option no member declares, a module no file
`<name>.rs` nor folder `<name>/` under the `src/` of its crate bears, an exception whose crate no
longer turns the option on outside the tests, by a declaration that is not of
`[dev-dependencies]` or by one of its features, a program that is not a member) is refused
(`test-list-unknown`): the list keeps nothing dead.

The list cannot be left short of a module either. The check reads the sources under the `src/`
of every member that is not of the tooling, and refuses every module placed behind a barrier of
the tests that the list does not name (`test-module-unlisted`), that is written within its
parent's file, `mod name { … }`, where no file of a module of aids holds it
(`test-module-inline`), or that is placed in a file a `#[path = "…"]` names, whose name may be
another than the module's (`test-module-path`). A link under the `src/` of such a member is
never followed, and is told (`test-source-link`). A barrier of the tests is a condition true only
with an option of the tests of the crate that no exception admits:
`#[cfg(feature = "conformance")]`,
`#[cfg(any(test, all(feature = "test-support", debug_assertions)))]`. A module behind an option an
exception admits (the reference backend the test pattern ships) is not refused: the graph of each
program holds it instead. The code of tests is not read: a module under `#[cfg(test)]`,
`#[cfg(all(test, unix))]` or any condition true only in the tests, and every file below it, is
never opened, as it is never compiled outside the tests. The sources are read as
`dev.hardcoded.check` reads them, along the tree of the modules, in parallel on the threads of
`dev.hardcoded.threads`.

One exception: one aid of `t3dd_base::test_support`, the bound of a wait of the tests
(`TEST_WAIT_LIMIT`), is opened by the option alone, without the debug assertions, as the profile
`bridge-alloc` builds the tests of `t3dd_gpu_metal` without them, and they take that bound. It
never enters a build shipped either: the option is turned on only by a declaration of
`[dev-dependencies]`, which the check holds. The tests in an optimised build run by the profile
`test-optimized`, which keeps the debug assertions.

The layer of an engine crate is declared in three places that must agree:

- the table `tools/crates.tsv`, which is the authority;
- the manifest of the crate, in `[package.metadata.t3dd]`, under the key `couche`;
- the generated map `docs/regles/16-decoupage-en-crates.md`.

A crate may depend on a crate of its own layer or of a lower layer. Engine crates live in
`crates/`. A member that lives elsewhere, such as tooling, has no layer: it may depend on
any engine crate, and no engine crate may depend on it.

Its result is below. The command fails (`dev.crate_graph.violations`, status `1`) when there
is a violation, the violations in its result.

```json
{
  "members": 0,
  "engine_crates": 0,
  "dependencies": 0,
  "games_checked": [],
  "games_absent": ["examples/p1-simulation"],
  "passed": true,
  "violations": [ { "kind": "...", "message": "...", "fields": "{\"crate\": \"...\"}" } ]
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
| `violations` | one object per violation: its `kind`, a `message` that says what is wrong, and its `fields`, a JSON object written as text: the crate, the dependency, the key, the file… as they apply |

The games are those of `dev.crate_graph.game_workspaces` (its default is in the table of the
settings of the tooling); only the project file changes it. The domains no module may own,
those of the foundation, of the `t3dd` tool and of the tooling (`dev`), and the domains
reserved for one module, are the lists the command registry publishes (`t3dd_command`): one
list for the engine and for this check.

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
| `domain-reserved` | a module takes, by its name or among its `extra-domains`, a domain reserved for another module | take a domain of its own |
| `public-dep-not-a-dependency` | `public-deps` names a crate the crate does not depend on | correct the list |
| `build-script-unjustified` | a crate of the workspace has a build script and no `build-script = "<design>#<section>"` | write the key, pointing at the section of the design that justifies the script |
| `justification-not-found` | a `build-script` key, or the `design` of a feature tied to a platform, names a file or a section that does not exist | point at an existing design and heading |
| `tool-in-game` | a crate of `kind = "tool"` is in the graph of a game (the crates a build of it links, below) | remove the dependency from the game |
| `editor-module-in-game` | a module whose only host is `editor` is in the graph of a game (the crates a build of it links, below) | remove it from the game, or mark it for development |
| `module-not-on-server` | a module whose `hosts` do not name `server` is in a program built for the server: a program whose graph holds the module `server` | remove it from that program |
| `effects-on-server` | a crate of the visual effects is in a program built for the server | remove it from that program |
| `macro-support-in-game` | a game reaches `t3dd_macro_support`, the helpers of the crates of procedural macros, by a path that goes through no such crate; the message names the path | take the helpers only from a crate of procedural macros: built for the machine that compiles, they never enter the program |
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
| `test-option-outside-tests` | a declaration of `[dependencies]` or `[build-dependencies]`, of any platform, turns on an option of the tests of its dependency, `test-support` or one of `tools/hors-livre.tsv`, with no exception of the list for it | ask it from `[dev-dependencies]` only |
| `test-option-by-feature` | a feature that is not an option of the tests turns one on: the crate's own (`default = ["test-support"]`, `foo = ["test-support"]`), or a dependency's (`dep/test-support`, `dep?/test-support`) | remove it from the feature, and ask the option from `[dev-dependencies]` |
| `test-list-unknown` | a line of `tools/hors-livre.tsv` names nothing of the workspace | remove the line or correct it |
| `test-module-unlisted` | a source of a shipped crate places a module behind a barrier of the tests, and `tools/hors-livre.tsv` does not name it | name it there: kind `module`, name `<crate>/<name>`, with its reason |
| `test-module-inline` | a source of a shipped crate writes a module behind a barrier of the tests within its own file, `mod name { … }` | move it to a file of its own, and name it in the list |
| `test-module-path` | a source of a shipped crate places a module behind a barrier of the tests in a file a `#[path = "…"]` names | remove the `#[path]`, so that the file bears the name of the module, and name it in the list |
| `test-source-link` | a link lies under the `src/` of a shipped crate: the check never follows it | replace it with the files themselves |
| `test-support-turns-on` | the option `test-support` of a crate turns on a dependency or a feature | declare it `test-support = []` |

The command needs `Cargo.lock`, `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md`,
`tools/hors-livre.tsv`, the designs under `docs/specs/` and `docs/regles/04-stack-imposee.md`. If one is missing or
cannot be read, or if no design has the section where dependencies are cited, the command
fails with an error instead of reporting a pass.

The graph of a game is the one Cargo resolves for it on each of the three systems, with
`cargo metadata --locked`: the lock file must be up to date. It holds the crates a build of
the game links: its normal dependencies, without those of a build script or of a crate of
procedural macros, built for the machine that compiles. A crate of procedural macros the
game takes is in it; what that crate takes is not. `cargo metadata` resolves the features of
the whole workspace at once: the links are those `cargo tree --locked --package <game>` gives
for the game alone, so that a dependency only another member turns on does not count.

The justification of a build script, and the `design` of a feature tied to a platform, name a file
of the repository by its path from the root, never an absolute path nor one that holds `..`; a line
within a block of code of that file is no heading.

A value given by `--config` on the command line of a build is not seen by the check of the
`paths` key.

### Features tied to a platform

A feature that only one system can build is marked in its crate's manifest, with the
section of a design that justifies it:

```toml
[package.metadata.t3dd.platform-features]
metal-capture = { platforms = ["macos"], design = "docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md#4.2" }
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

## List the features of a system: `dev.features.list`

```
cargo xtask call dev.features.list
cargo xtask call dev.features.list --args '{"platform": "linux"}' --result-text argument
```

Its result: the `platform`, the `features` permitted, and `argument`, one argument
`--features=<crate>/<feature>,…`: every feature of the workspace, but those tied to other
systems and those that turn such a feature on. With no platform, it lists those of the
system it runs on. When the workspace has no feature, `argument` is empty. The steps of
`tools/check.sh` that built with `--all-features` pass this argument instead.

## Compile for other targets: `dev.target.check`

```
cargo xtask call dev.target.check --args '{"selection": "socle"}'
cargo xtask call dev.target.check --args '{"selection": "apple_mobile"}'
cargo xtask call dev.target.check --args '{"selection": "web"}'
```

| Selection | What it does |
|-----------|--------------|
| `socle` | compiles the crates of `kind = "socle"` for `aarch64-apple-ios` and `aarch64-linux-android`, without linking |
| `apple_mobile` | compiles the crates of the engine that carry code of iPhone and iPad (among them `t3dd_metal_bridge`, the Metal layer, and the crates of the foundation that have such code), every target of each, their tests among them, for `aarch64-apple-ios`, without linking; then analyses them with the lints of the workspace, as the `clippy` step does on the machine; then does the same again for the crates with options of their own behind which such code sits, with those options on |
| `web` | compiles the crates marked `web-target = true` in `[package.metadata.t3dd]` for `wasm32-unknown-unknown`, then analyses them with the configuration of `tools/clippy-web/`, which refuses what compiles for the web and fails when it runs: the clock and the date of the standard library, its threads, its files, its processes, its sockets and the resolution of a name into addresses, the directories and the executable of its environment |

The targets must be installed. The tooling installs none: the CI installs them; on another
machine, only the targets whose installation is agreed are installed, by `rustup target add
<target>` (on the machine of the maintainer, those he has agreed to). A target that is missing
is refused by its name
before anything is compiled (status `3`, `details.reason` = `target_missing`), with the
command that installs it. When no crate is
selected, the result says so (no crate in `crates`, no target in `targets`), a line on standard
error too, and the command succeeds. Each target is compiled on its own, so that what is refused belongs to its target.
The result gives the `crates` selected and, in `targets`, one entry per target: the `target`,
the `failed_step` when one failed (`check`, the compilation, or `clippy`, the analysis, for
the web and for `apple_mobile`), the `failed_options` of the pass that failed first (for
`apple_mobile`; empty when the pass with the default options failed), the `refused_crates`,
named by their package (a build script that does not compile is its package's), and, for the
analysis for the web, the `refused_calls`, each with its file, its line and its lint; a
refusal of the analysis for `apple_mobile` names its crate only, and the text on standard
error says where. A build script that compiles but fails when it runs (the C of an allocator
without the right compiler, for instance) gives no message of the compiler: the step is
failed, `refused_crates` stays empty, and only the text Cargo writes on standard error names
the crate. A warning fails its step too, as the ordinary checks refuse one: Cargo does not
fail a build for its warnings when it gives its messages as JSON, so the command refuses each
warning it reads, and names its crate in `refused_crates`. A step that refuses fails the command
(`dev.target.step_failed`, status `1`). Cargo gives the messages of the compiler as JSON; the
command writes their text on standard error as they come.

The analysis for the web sets a condition of compilation of its own, `t3dd_web_analysis`,
which nothing else sets; the workspace declares it in its lints, so no other compilation
warns of an unknown condition. In this analysis, a crate marked for the web is also compiled
for the host when a crate of macros depends on it, and the lists judge that compilation too.
Code of such a crate that the web target never compiles and that calls what the lists refuse
(the clock of the system on the host side, for instance) states an expectation with its
reason, under both conditions together, never a permission (`#[allow]` is refused by the
check of the rules):

```rust
#[cfg_attr(
    all(
        t3dd_web_analysis,
        not(all(target_arch = "wasm32", target_os = "unknown"))
    ),
    expect(clippy::disallowed_methods, reason = "host side only: never compiled for the browser")
)]
```

Outside the analysis, and in the compilation for the web, the attribute does not exist. The
analysis refuses any expectation not met in a crate it analyses, not only those under its
condition: one whose call was removed, one on code that calls nothing, or one met only when
compiling for another target. The step then fails at `clippy` and names the crate in
`refused_crates`; such a refusal is not a call, and never appears in `refused_calls`.

The crates of `apple_mobile` are a list kept in the tool (`APPLE_MOBILE_CRATES`, in
`xtask/src/features.rs`). The selection `socle` compiles the libraries of the foundation only,
never their tests, so a crate of the foundation with code of iPhone and iPad is in the list
too. For each crate, the list also names the options of the crate (Cargo features) behind
which such code sits: after the pass with the default options, a second pass compiles, then
analyses, those crates with their options on (the list says which). When that pass fails
first, `failed_options` names its options in the result.

`apple_mobile` goes on past a crate that fails (Cargo's `--keep-going`): every crate of the list
that does not depend on it is compiled and analysed all the same, and every step of both passes
runs. `failed_step` is the step that failed first, and `refused_crates` names every crate a step
refused. A crate left out because one of its dependencies failed is not named: the dependency
is. The result names neither the crates left out so, nor the step and the pass that refused
each crate after the first failure: the text of the compiler on standard error shows where each
refusal comes from.

`mimalloc` compiles for iOS: `t3dd_alloc` takes its option `extended`, which does not build
there, only on the targets where it builds ([The engine's allocator](../memory/allocator.md)). Every
crate of the list compiles for iOS, with its tests. On a machine without the Android kit, the
step `mobile-targets` still fails, for that reason only: the part of the foundation names the
two variables of the kit, and the part of iOS runs all the same.

A test of the tool reads the manifest and every Rust file of each crate of the engine,
whitespace left out, for `target_os = "ios"` or `target_vendor = "apple"`, and, in the
manifest only, for the name of an iOS target (`-apple-ios`, as in a table
`[target.<target>.…]`, but sought anywhere in the manifest, comments included); a condition
between escaped quotes in a key of a manifest is read too. The marks are read in the whole text
of a Rust file, its comments and strings included. A crate that names one and is not in the
list fails it, and so does a crate of the list that names none: the list is exactly the crates
of the engine with such code. A marked file whose module is declared behind an option the list
does not turn on fails it too, and so does an option of the list that is none of its crate's.
The options of a module are read in the condition written before each `mod <name>` of it, or
of a module that holds it (back to the item before), and in the inner attributes at the head
of the file (`#![cfg(feature = "…")]`); an option inside a `not(…)`, at any depth, must be off
and gates nothing. Nor does the option `test-support` inside an `any(…)` that holds `test` among
its own operands, at any depth (`any(test, all(feature = "test-support", debug_assertions))`, the
condition of the aids of a crate's tests): the pass with the default options compiles every
target, the tests among them, so it compiles that code already, and no shipped library holds it.
Any other option there still gates, as does one under `all(test, feature = "x")`, or alone: the
code it opens in a library, without the tests, is compiled by no other pass. Comments are left out
before the conditions are read. The crates of the tools are left out: they never run on a phone. Apple TV
and Apple Vision Pro are not compiled by this selection for now.

The test reads the code as text, not as the compiler does. What it does not see:

- a condition written another way: through an alias of configuration (a name that a build
  script sets for a group of systems, used as `#[cfg(<name>)]`), it is no mark;
- a condition on an option written elsewhere in a file, around an item rather than a module;
- in an inner attribute at the head of a file, a raw string holding `"` (`r#"…"#`) or ending
  with `\`, or a character between apostrophes such as `'"'`, `'['` or `']'`: the head is read to the bracket that closes each attribute,
  skipping ordinary strings only, so it ends too soon (a condition after it is not read) or
  too late (a condition further down the file is read as the file's);
- a module whose file is named by `#[path = "…"]`: the condition before its `mod` is not
  linked to that file;
- a test, an example or a benchmark that `required-features` keeps out of a build: the
  selection skips it unless its options are on, and the test does not read that key;
- a build script (`build.rs`) that tests the target by its environment
  (`CARGO_CFG_TARGET_OS`, `TARGET`): it is no mark;
- an option on by default (`default = ["x"]`) under which a module sits behind `not(feature =
  "x")`: neither pass compiles that module, and the test does not read the default options;
- an option that turns on another one: only the option written in the condition is asked for;
- two modules of the same name in one crate: each lends its condition to the other's file;
- code under `test-support` inside an `any(…)` that holds `test`: the option is not asked for, so
  that code is compiled for iOS only in the form where `test` holds, with the tests.

What it refuses, or asks for, that the compiler would not:

- a condition such as `any(target_os = "ios", feature = "x")` before a marked module asks for
  `x`, though the pass with the default options compiles that module already: add the option
  to the crate in the list to lift the refusal;
- an option named in any inner attribute at the head of a marked file, not only in
  `#![cfg(…)]` (in `#![cfg_attr(feature = "x", …)]`, for instance), is read as a condition
  of the file and asked for, unless it is `test-support` under an `any(…)` that holds `test`;
- a mark in a comment or a string of a Rust file, or a target named in a comment of a
  manifest, makes the crate one with code of iPhone and iPad: it must then be in the list;
- `target_vendor = "apple"` holds on macOS as well: a crate that guards code of macOS by that
  mark is compiled for iOS too, and is in the list, rightly, since that code compiles there.

The phone targets are compiled without linking, but a build script of the foundation
compiles C: `t3dd_collections` depends on `t3dd_alloc`, whose allocator, mimalloc, is
written in C. For iOS, the compiler of Apple's kit serves. For Android, the C compiler and
the archiver of the Android kit must be named by two variables:

| Variable | What it names |
|----------|---------------|
| `CC_aarch64_linux_android` | the clang of the Android kit for the target: `<kit>/toolchains/llvm/prebuilt/<host>/bin/aarch64-linux-android<API level>-clang` |
| `AR_aarch64_linux_android` | its archiver: `<kit>/toolchains/llvm/prebuilt/<host>/bin/llvm-ar` |

When one of them is not set, the selection `socle` stops before it compiles anything,
names both, and is refused (status `3`, `details.reason` = `c_compiler_missing`), instead of
a build script failing in the middle of the compilation. The CI sets them from the Android
kit its macOS runner holds, for API level 21.

## Check the interface of the maths crate: `dev.math_api.check`

```
cargo xtask call dev.math_api.check
```

The maths crate, `t3dd_math`, keeps the libraries it wraps inside: `glam`, `wide` and
`ultraviolet`. This command reads its source and refuses every public item whose signature
names one of them:

- a function or a method: its parameters, its result, its generic parameters, their bounds
  and defaults, its `where` clause;
- a public field of a structure or a union, a field of a variant of a public enumeration,
  and the generic parameters of the type;
- the type of a public constant or static, a type alias and its generic parameters;
- an implementation: its header (the type and the trait of a trait implementation, the
  generic parameters and their `where` clause), its associated types (`type Target =
  glam::Vec3A` in an implementation of `Deref` opens the whole library), its associated
  constants, its methods;
- a public trait: its super-traits, its generic parameters, its associated types and
  constants, its methods;
- a re-export, `pub use glam::*` among them, and any glob import of a library, public or
  not: what it brings cannot be followed.

An implementation of a trait the crate keeps to itself is seen by no other crate: it is left
out. A name brought by `use`, by `extern crate … as` or by a type alias is followed, through the
modules of every file of the crate; one a macro brings is not: it is a reading of the text. An item marked `pub` counts as public wherever
it is; what only the tests compile is left out.

The result: the `files` read and each `exposed` signature (its file, the item, the line the item starts on, the library).
The command fails (`dev.math_api.library_named`, status `1`) when one is found. It is the
step `math-api` of `tools/check.sh`.

## Read the use of the maths crate: `dev.math_usage.measure`

```
cargo xtask call dev.math_usage.measure
```

The interface of the maths crate grows on demand: a method exists only once a crate needs
it. This command reads, for each crate of the engine that depends on `t3dd_math`, the public
elements of `t3dd_math` it names (types, functions, methods as `Type::method`, constants),
and lists the public elements no crate names: candidates for removal. It is a reading of the
text: a crate names an element when its source holds the identifier of the element, outside
comments and literals, so a method named like a method of another type counts as named. A
record for the report of a work package: no threshold, no step. A source or a manifest that
cannot be read fails the command (`dev.math_usage.read_failed`, status `1`).

## Check the hard-coded values: `dev.hardcoded.check`

```
cargo xtask call dev.hardcoded.check
cargo xtask call dev.hardcoded.check --args '{"paths": ["crates/t3dd_base/src"], "allowed_literals": [0, 1, 2]}'
```

No value of behaviour is written as a bare number in the code of the engine, of the tooling,
of the examples or of the benches: a value is a setting, or a constant with a name and a reason.
The check reads every file of Rust under the paths of `dev.hardcoded.paths` (by default the code
of the crates of the engine, of `xtask`, of every program of `tools/`, of every example of
`examples/`, and of every bench of `bench/`, its machine side `bench/shared` and the programs of
its own folders (`bench/<bench>/<program>/src`) with it, as the table of the settings of the
tooling says; `*` stands for any text within one part of a path). An example is a model the
authors of a game copy: it holds rule n°4 as the engine does. So does every bench written from
2026-11-29: its parameters of experiment are options of its program or declared settings, and it
has nothing to declare to be read.

The folders and files of `dev.hardcoded.excluded_paths` are left out of every path: by default
the fourteen preparatory benches present in `bench/` on 2026-11-29 (`bench/prep-*`), whose numbers
were measured as they are written and stay so, by the decision of the maintainer. Each folder or
file is named whole, never with `*`; the root of the repository (`.`, `./`) is refused, since it
would leave everything out and the check would pass reading nothing; and a folder or file of the
list that no longer exists is refused (status `2`, the path named), so that the list keeps
nothing dead. The list is closed: a test of the
tool fails when a folder of it is none of the fourteen, or when a folder of `bench/` that holds
sources is read by no path; a new bench lifts its numbers, it never enters the list. A path writes each
name as the disk does: one that differs by its case, which a disk may open all the same, is
refused, since the files read would never match it. To check a
preparatory bench all the same, give the argument `excluded_paths` (`[]` reads them all). It
reads the files in parallel on the threads of `dev.hardcoded.threads` (one per core the machine has by default,
never more than the cores nor than the files; set it to `1` while a bench holds the machine, or give the argument
`threads`), and refuses every numeric literal in the position of an expression, but:

- in an attribute: `#[setting(default = 4)]`, `#[reflect(range(1..=8))]` are declarations.
  Every attribute is left out, not only those of a declaration: `#[repr(align(64))]` or
  `#[cfg_attr(…)]` holds a number the check does not read, which the review keeps watching;
- in a `const` or a `static` whose documentation starts with `Fixed (<kind>):` and a reason,
  `<kind>` being `math` (a mathematical or physical constant), `format` (the identifier or the
  version of a format or a protocol), `standard` (a value a standard, an interface or the
  hardware imposes) or `structure` (an invariant of structure the code relies on); the length
  of an array in the type of such a constant with it:

  ```
  /// Fixed (format): the version of the file format, written in its first bytes.
  const FORMAT_VERSION: u32 = 3;
  ```

- in a constant whose documentation starts with `Setting default (<key>):` or
  `Setting bound (<key>):`, `<key>` the name of the setting: the default or a bound of a setting
  of a crate the settings registry cannot reach (the foundation under `t3dd_settings`), or of a
  setting of the build, which the declaration of the setting reads; or the default or a bound of
  an option of a program outside the game, an example or a bench (`Setting default
  (p0_profilage.frames):`), which no declaration of the registry names. The check lists these
  constants, with their key and their path in their crate (`setting_constants` in the result),
  for the coverage of the settings to join them to the declarations; those of the options of the
  examples and the benches stay unverified by rule, until the tool `t3dd` reads the declarations
  of the game and leaves them out of the join (the examples and the benches are no modules of
  the game). A default is `pub`, for the
  declaration in another crate to read it; a bound is `pub` or `pub(crate)`, for a check of its
  crate to read it too (`pub` in a private module is seen in the crate as well). One seen less
  far (no `pub`, `pub(super)`, `pub(in …)`, or a default `pub(crate)`) is refused at its name,
  whatever it holds (`setting-constant-not-public`). A constant `Fixed (<kind>):` of a limit of the
  structure, a format or a standard may be named in the attributes of a setting
  (`#[reflect(range(2..=MOST_GRAPHS))]`, `#[setting(default = MOST_GRAPHS)]`): its value is
  written once, in the constant. A default or a bound of any other setting is written only in
  its declaration, never in a constant;
- a literal of `dev.hardcoded.allowed_literals` (its default is in the table of the settings of
  the tooling), whatever its suffix, a whole float with it (`1.0` for `1`); `-1` is the value
  `-1`. Not when it is alone the value of a
  constant: a `const` or a `static` of a type of number whose initializer is one literal, even
  one of the list, says what it is by its phrase, `Fixed (<kind>):` or `Setting …`
  (`constant-without-phrase`). A counter at zero (`AtomicU64::new(0)`), a value built or an
  expression is not aimed at:

  ```
  const RETRIES: u32 = 1; // refused: constant-without-phrase
  /// Fixed (format): trials are numbered from one, as the result writes them.
  const FIRST_TRIAL: usize = 1; // admitted
  ```

- what is only structure, even written in decimal: the index between brackets (`b[8]`), the
  field of a tuple (`t.0`); the shift of an
  operation on bits (`x >> 32`, `1 << 8`, `x <<= 4`); the base of a conversion of a number
  (`u64::from_str_radix(s, 16)`, `char::from_digit(d, 10)`, `c.to_digit(10)`,
  `c.is_digit(16)`). A number inside a computation there is not structure (`b[i * 3]`: the `3`
  is refused), nor is a bound of a range between brackets (`&b[4..12]`, `&t[..100]`: a length,
  refused). The number of bits or bytes of a type is written by its constant (`u64::BITS`,
  `size_of::<u64>()`);
- a literal written in binary or hexadecimal (`0xFF00`, `0b100`) that is an operand of another
  operation on bits (`&`, `|`, `^`, `!`, their assignments, and the value shifted), through
  parentheses and a cast;
- the code of tests: an item marked `#[test]`, or `#[cfg(test)]` (and a `cfg` that holds only
  in tests, `all(test, …)`), and the files of a module of tests declared `#[cfg(test)] mod
  name;`, with the folder of its own modules. The modules of the root of a crate lie beside it,
  at the places Cargo looks at by itself as in a file the manifest names (`path` of a target,
  `build` of the package);
- the aids of the tests a crate shares with other crates, under
  `#[cfg(any(test, all(feature = "test-support", debug_assertions)))]` (the two barriers in
  either order), and under `#[cfg(any(test, feature = "test-support"))]`, the form of the
  exceptions the rules of the project name (see the option `test-support` under
  `dev.crate_graph.check`). The option alone, the two barriers without `test` in an `any`, another
  name, or another barrier beside the option (`all(feature = "test-support", unix)`) leaves the
  code checked.

A number written between `::<…>` after a method or a function is in the position of an
expression, and refused unless the list admits it: `v.as_chunks::<4>()` refuses the `4`, and
`collect::<Vec<[u8; 16]>>()` the `16`, a length; name it with a constant
(`v.as_chunks::<HEX_DIGITS_PER_BYTE>()`).

A literal in a pattern (`3 =>`, `10..=20`, `Some(5)`) is not in the position of an expression
and is not read: the patterns of the engine decode a format (the numbers of variants, widths of
types, months, a control character). The shift of a literal by a literal (`1 << 20`) stays
admitted as structure: those of the engine build masks of bits. The review keeps watching both
for what the check lets through there: a capacity or a threshold hidden in a shift or a
pattern. The arguments of a macro are read when they read as expressions separated by commas
(`assert!`, `format!`, `vec!`), or as the `[value; count]` of `vec!`; of `matches!`, the value
and the guard of the pattern (`if …`), the pattern itself refusing no number, as any pattern.
The constants a pattern names, a bound of a range among them (`0 | LEAST..=MOST`), are listed
for the join of the coverage of the settings as those of an expression. Any other invocation
(`json!`, `thread_local!`, `quote!`, a macro of a syntax of its own) is read token by token,
and every number in it is refused unless the list admits it: an invocation is never skipped.
Token by token, a minus is the sign of the number after it unless it follows an operand (a
name, a number, a bracket that closes, or `?`): `return -1`, `in -1..n` and `{ "least": -1 }`
hold the value `-1`, while `a - 1` and `n? - 1` subtract. A keyword after which an expression
starts (`return`, `break`, `in`, `match`, `if`, `while`, `else`, `yield`, `move`) is no operand.
The body of each
rule of a `macro_rules!` is read: its fragments named as identifiers and its repetitions
unrolled once, as statements, or as an expression; a body that reads as neither is read token
by token, and every number in it is refused unless the list admits it.

| Reason | What it refuses |
|--------|-----------------|
| `literal-in-expression` | a literal in an expression, outside a constant |
| `literal-array-length` | the length of an array written as a literal: in a type (`[u8; 32]`) or in `[value; 32]`; name it with a constant |
| `fixed-constant-without-kind` | a literal in a `const` or a `static` whose documentation does not start with `Fixed (<kind>):`, one of the four kinds, and a reason, nor with `Setting default (<key>):` or `Setting bound (<key>):` |
| `setting-constant-not-public` | a constant of a setting seen less far than its kind admits, whatever it holds, refused at its name: a default is `pub`, for the declaration in another crate to read it; a bound is `pub` or `pub(crate)` |
| `constant-without-phrase` | a `const` or a `static` of a type of number whose initializer is one literal of the list admitted, without the phrase that says what it is |

The result says, for each literal refused, its `file`, its `line`, its `column` (at its minus for
a negative one), the `literal` as written, its sign with it (the name of the constant for a
constant refused whole), and its `reason`; the `files` read and the `test_files` left out; and the
`setting_constants`, each with its `file`, its `line`, its `kind` (`default` or `bound`), its
`key` and its `path`; and the `build_settings`, each call of `build_setting!` whose key and
variable are written as texts, with its `file`, its `line`, its `key` and its `variable`. It is
blocking: one literal refused fails the command (`dev.hardcoded.literals_refused`, status `1`),
and with it the step `hardcoded` and the CI. A file that does not read as Rust fails it too
(`dev.hardcoded.read_failed`): it is never read as « nothing found ». So is a path that names no
file of Rust (status `2`), so that a misspelt path never checks nothing, and so is a link, in a
folder read or named by a path (status `2`, the link named): it is never followed, since it
could lead out of the repository or around in a loop. The same walk of the files serves
`dev.math_api.check` and `dev.math_usage.measure`.

A path given by hand reads what the default path reads: a folder that holds a package
(`crates/t3dd_math`) is read without its `tests/`, `benches/`, `examples/` and `target/`; a
folder of tests named itself (`crates/t3dd_math/tests`) is read, since it is what was asked. A
folder inside a crate (`crates/t3dd_math/src/vector`) leaves out the modules of tests that the
files above it declare (`#[cfg(test)] mod tests;` in `src/vector.rs`), as the whole crate does.
The written numbers of the variants of an enumeration are admitted when the documentation of
the enumeration starts with `Fixed (<kind>):` and a reason, as for a constant:

```
/// Fixed (format): the kinds of a value, numbered as the format writes them.
#[repr(u8)]
pub enum ValueKind {
    Unsigned = 1,
    Signed = 2,
}
```

**Check another working tree.** The check reads the repository that holds the folder it runs
in, and a path is always relative to its root: an absolute path is refused. To check the files
of another working tree with the check of this one, give its root, an absolute path, in
`root`:

```
cargo xtask call dev.hardcoded.check --args '{"root": "/work/other-tree", "paths": ["crates/t3dd_math/src"]}'
```

The paths stay relative to that root, and the values of the settings are those of its own
project file (`settings/project.toml` under that root), as its own step would read them. A
root that is relative, a folder inside a repository but not its root, or a folder in no
repository is refused (`command.invalid_arguments`, status `2`).

A false alert is lifted by a constant named and justified, or by the list admitted, through the
project file: each addition is then reviewed. What the check cannot judge stays with the
review: a constant said `structure` that is a choice of behaviour, a value hidden in a
computation, a flag written `true`, a text that carries a behaviour.

## Check the coverage of the settings: `dev.settings_coverage.check`

```
cargo xtask call dev.settings_coverage.check
cargo xtask call dev.settings_coverage.check --args '{"report_dir": "/tmp/coverage/<date>/"}'
cargo xtask call dev.settings_coverage.check --arg write_report false
```

The coverage of the settings is whole when every setting the engine declares has the origin of
its default, bounds and a unit for a number, a description, a group or `group = none`, a source
besides its default, the reason of a moment of effect that waits, and says whether it depends on
the machine; and when its default lies within its bounds on every profile of host and every
synthetic machine. The command, in four points, each the event
`dev.settings_coverage.step_done`:

1. it runs the test `settings_coverage` of `t3dd_settings` alone (`cargo test --locked
   --workspace --exclude xtask <permitted features> --test commands_coverage -- --ignored
   --exact settings_coverage --show-output`, the permitted features those of
   `dev.features.list`): the workspace is selected as the step `test-all-features` of
   `tools/check.sh` selects it, so that the two share their build, whichever runs first, and no
   crate is compiled a second time; on a system that is none of the platforms of the features, the command
   fails as `dev.features.list` does;
   the test is kept out of a plain `cargo test`, so that the step `test` does not run it a
   second time. It checks the declarations present by the one rule of `setting.coverage.check`,
   and prints the settings checked, the defaults still to measure, and the settings said not to
   depend on the machine whose default comes from a measure on the machine of measure, to read
   again, and, after the line `constants named by the declarations, for the join of
   dev.settings_coverage.check:`, each constant its declarations name, one per line,
   `<setting> (<kind>) <- <path written>`;
2. it checks the game `game`, or, when the call names none, the games of the workspace (the
   setting `dev.crate_graph.game_workspaces`, which the project file may change), with
   `setting.coverage.check`, through the tool `t3dd`, without a window: it builds the tool and
   each game for development (`cargo build --locked`, the game with its feature
   `t3dd-development`); it launches the game in folders of its own, under the temporary folder
   of the system (its project and the folders of the person, given as facts); the tool calls
   it (`t3dd --attach <process> call setting.coverage.check --json`, with the same folders)
   until it answers, a pause of `dev.settings_coverage.game_look_ms` between two calls, within
   `dev.settings_coverage.game_wait_ms`; then the game is stopped and its folders removed,
   whatever the call gave, a failure included (an interruption from the terminal, `Ctrl-C`,
   reaches the game too, in the group of processes of the check, and stops it; its folder then
   stays in the temporary folder of the system, to its cleaning). A game that ends
   or does not answer in time fails the point, with what it wrote on its error stream; so does
   a declaration of a game incomplete, each named with what it lacks. The point says, for each
   game, the settings it declares, its defaults still to measure and the constants its
   declarations name (`game_said`). Until a game and the tool exist in the workspace, the point
   says it was not run, and why for each game, and its event says « not run », never
   « passed »; a game that cannot be read while another one can fails the point, before
   anything is built, so that the check never passes over a game it did not read;
3. it joins the constants of settings that `dev.hardcoded.check` lists (`Setting default
   (<key>):`, `Setting bound (<key>):`, under `dev.hardcoded.paths`) to the constants the
   declarations name, as the test of point 1 printed them: a constant is joined when the
   declaration of the setting it cites names it, for what it holds (its default, or a bound), by
   any path that names it. The join compares the constant, never the path written: its name,
   the type of its `impl` (the part before the name, when it starts with a capital), and its
   crate when the path starts with a crate that holds constants of settings. Its module, the
   re-export at the root of its crate (`t3dd_reflect::MOST`), or a path written from within its
   crate (`crate::forms::PATH_BYTES`, or the name alone) all name it. A test that passed without
   printing the list fails the point: the join never reads an empty list in silence. A bound
   that the attribute of a setting cannot say (a range with a hole) lives in a constant
   `Setting bound (<key>):` read by the check of its set: it is joined when the body of that
   check (`#[settings(…, check = function)]`), or of a function it calls by name in its crate,
   names it, the code of tests left out. A path that names two constants listed, of one
   name, setting and kind in two modules of a crate, fails the point: it joins neither. The
   test
   freezes the declarations of `t3dd_settings` only; the constants the declarations of the
   games name, as point 2 reads them, are joined too. A game registers the sets of its hosts
   only: the constants of the other crates, of the benches and of the tooling are joined by
   nothing, and are said unverified (`unverified_setting_constants`, `<key> (<kind>) <- <path>
   (<file>:<line>)`), without a failure, until the declarations of every set of every host are
   given; from then on a constant not joined fails the point. The same
   point fails when two keys of build settings give the same variable of the build (`a.b_c`
   and `a_b.c` both give `T3DD_A_B_C`): it compares the variables written beside the keys in
   the calls of `build_setting!`, which the compilation checks are those of their keys;
4. it writes the dated report, `settings-coverage.json` (format `t3dd.settings-coverage.v1`: the
   date, whether the test ran, whether it passed and what it printed, the games and what their
   point said, the constants unverified), in the
   folder of `dev.settings_coverage.report_dir`, never over a report that exists (status `3`,
   `result_exists`), never in a folder git sees (status `3`, `results_dir_seen_by_git`). The
   report of a work package copies it. With `write_report` at `false` (the setting
   `dev.settings_coverage.write_report`), nothing is written: the point says « not run », and
   the result alone holds what the report holds.

The result says whether the coverage is whole (`passed`), the `date` of the call, whether the
test ran (`test_ran`), what it printed, the `games` and what their point said, the constants
unverified, and the file of the report, empty when none is written. A coverage that is not whole fails the command
(`dev.settings_coverage.incomplete`, status `1`), and the step `settings-coverage` with it; the
message says whether the test failed (its output names each setting incomplete) or did not run
(not built, or not found by its whole path). The step calls it with `write_report` at `false`:
ten runs of the step leave nothing on the disk, and an interruption stops the script as for any
other step. A report to keep is written by a call by hand, in the folder of
`dev.settings_coverage.report_dir`.

## Check the build settings at their bounds: `dev.build_settings.check`

```
cargo xtask call dev.build_settings.check
```

A numeric build setting is fixed when a crate compiles: its variable of the build,
`T3DD_` and its key in capitals, each dot an underscore (`T3DD_SCENE_QUERY_ANCESTOR_WINDOW`
for `scene.query.ancestor_window`), gives its value, or its default when it is not set. Besides
a whole number, the variable takes two words: `least`, the least value the setting admits, and
`most`, the most. The crate resolves them when it compiles, and a build reads the bound as it
would read the number: it costs nothing when the program runs. Any other text that is not a whole
number stops the compilation, the key, the variable, the bounds and the two words in the
message.

```
T3DD_SCENE_QUERY_ANCESTOR_WINDOW=most cargo test --package t3dd_scene
```

The ordinary steps compile every build setting at its default. This command plays the tests
of each crate that reads one at both bounds. It reads the calls of `build_setting!` under the
paths of `dev.hardcoded.paths`, as `dev.hardcoded.check` reads them, and, for each, the key,
the variable, and the crate: the member of the workspace whose folder holds the file. A member
that compiles that file as one of its own, by a `#[path]` on a module (plain or under
`cfg_attr`) or an `include!` of a literal path, in its folders `src`, `tests`, `benches` and
`examples`, its `build.rs`, or the file one of its targets starts from wherever its manifest puts
it, compiles the setting too, and so does one whose file so compiled declares it as a module in
its turn (`mod name;`), at any depth: its tests are played with the same
variables (the macros of the reflection compile the file of the tables of the patterns of the
reflection). An `include!` of anything but a literal path fails the command
(`dev.build_settings.check_failed`), its file named, with what to write instead: the tool could
not say what it compiles. A member that declares a setting fixed by the build
(`takes_effect = build(…)`) whose key is that of a build setting of another member shows the
value that member compiles: its tests are played with that variable too (the settings of the
tasks show the pieces of the probe, which the topology compiles). Its key is the domain of its
set (`#[settings(domain = "…")]`) and the name of its field, or the name
`#[reflect(rename = "…")]` gives, joined by a dot; it is read in the files where Cargo looks for
the code of the member, and in those its targets start from. The list is never written in the
tool.

What the reading of the borrowed files does and does not see:

- it runs on the threads of `dev.hardcoded.threads` (one per core by default, never more than
  the cores nor than the files);
- a file that is not UTF-8, or that does not read as Rust, is passed over: it compiles nothing;
- a `#[path]` or an `include!` written in the body of a macro (`macro_rules!`, or the tokens a
  macro takes) is not seen: that body is not read as code;
- `include!(concat!(env!("OUT_DIR"), …))`, with or without `std::` or `core::`, names the code a
  build script writes in its folder of output: made by the build, never a file of the
  repository, it declares no build setting and is passed over. Any other `include!` that is not
  a literal path fails the command;
- `include!`, `concat!` and `env!` are seen by the names of the standard library alone, bare or
  after `std::` or `core::`; a macro of the same name from another crate is not an `include!`.

Then, crate by crate, in the order of their names, it runs `cargo
test --locked --no-fail-fast --package <crate>`, every feature of the crate permitted on this
system on (as `dev.features.list` gives them), every variable of the crate set to `least`, then
the same with every variable set to `most`. What Cargo and the tests say goes to standard error
as it comes; a line ``-- <crate> with <variables> at `<bound>` `` announces each run, and a
line ``<crate> at `<bound>`: passed`` (or `FAILED`, with the tests that failed) ends it. The
builds go to `target/build-settings`, so that the build of the workspace is not compiled again
afterwards.

The result lists each crate (`package`), its `variables`, and one entry per bound in `runs`: the
`bound`, whether its tests built and `passed`, and the `failed_tests`, by the names the test
harness gives them. The command fails (`dev.build_settings.tests_failed`, status `1`) when the
tests of a crate fail or do not build at a bound; its message names each crate, the bound and
the tests that failed; when no test is named, it says that the build failed or that a test
program stopped (an overflow of its stack, an abort), as the output of Cargo above tells. A
test that fails at a bound but passes at the default supposes the default: the crate that holds
it must hold at either bound. The command fails with `dev.build_settings.check_failed` when the
declarations or the workspace cannot be read, or when a build setting is declared outside every member of the
workspace: no test would read it. The step `build-settings` of `tools/check.sh` is its call.

## Check a graph without options: `dev.bare_graph.check`

```
cargo xtask call dev.bare_graph.check --arg package t3dd_settings --arg refused toml_edit --arg refused toml_parser
```

It reads the graph of the normal dependencies of `package` built without its default features,
for every target (`cargo tree --locked --no-default-features --target all --edges normal
--prefix none --format {p} --package <package>`): a dependency of one platform only, Android,
iOS or the web, is read as the others are, whatever the machine that runs the check. It fails
(`dev.bare_graph.refused_found`, status `1`) when it holds one of the packages `refused`, each
named in `found`; `dev.bare_graph.read_failed` when Cargo cannot read it; a call without a
package or without a package to refuse is refused (status `2`). The step `settings-no-default`
calls it: a shipped game links neither `toml_edit` nor `toml_parser`, and the step would pass
in silence if one of them stopped being optional. The package and the packages refused are the
step's to name: the command holds none.

## Seal the test shaders: `dev.test_shaders.generate`

```
cargo xtask call dev.test_shaders.generate
```

The graphics boundary of the engine creates a pipeline only from a sealed artifact: a package
whose table of the BLAKE3 hashes of its artifacts is signed with Ed25519, under the public key
the engine was built with (the build setting `gpu.shader.trust_key`, read at compile time from
the variable `T3DD_GPU_SHADER_TRUST_KEY`). The tests that draw read such a package; this command
makes it, before they are built.

- **The mode of the real numbers.** A source is compiled in the mode the `manifest.toml` beside it
  asks of its entry points: one `math = "precise"` makes the whole source precise; without a
  manifest, the mode is `fast`. A mode that changes makes the package again.
- **The key of development of the machine.** At its first call, the command draws a key and
  keeps its seed in the folder of data of the person: `t3dd/dev-shader-key/seed` under
  `~/Library/Application Support` on macOS, never in the repository nor under `target/`. It
  cannot be made again: losing it changes the build key, which rebuilds the boundary and refuses
  every package made before. On the systems of the Unix family the folder is made `0700` and the
  file `0600`; a folder or a file whose rights let the group or the others in is refused
  (`dev.test_shaders.key_unreadable`), with the `chmod` that narrows them; the command never
  replaces nor removes it. On Windows, the folder of data is the person's alone by default. Two
  calls at once (two runs of the checks, two working trees) keep one seed: it is written whole
  to a file of its own, then linked in its place, which never replaces a seed there; such a file
  left by a call that was stopped is removed by the next call. The key is drawn even when nothing
  is compiled, so that the builds stay the same from one day to the next. On a system without
  Metal, where nothing is signed, a key that cannot be drawn does not fail the command: it says
  why on its error stream, and its `trust_key` is empty.
- **The package.** On a system with Metal, the command compiles each source of
  `dev.test_shaders.sources` into one `metallib` as the engine does by default: `slangc` writes a
  text of Metal, then `xcrun metal` compiles it, so that the same sources give the same bytes. It
  writes the table of their hashes, its signature, and a record of what made it: the hash of each
  source, the options of its compilers, the version of `slangc` (`slangc -v`) and the public key. Its folder is
  `dev.test_shaders.target_dir` under the target directory Cargo gives (`target/t3dd-test-shaders`
  by default). It is made again when a source, an option, the version of `slangc` or the key changes, or
  with `force`; otherwise nothing is run. It is made in a folder beside it, then put in its place
  whole: the old one set aside, the new one renamed, the old one removed. A seal holds the lock
  of a file beside the package (`<package>.lock`) while it reads, makes and puts the package in
  place: a second seal waits, then finds it made; under that lock, the folders a stopped seal
  left beside the package (`.new-*`, `.old-*`) are removed. With no source yet, the
  package holds none, and the command says so on its error stream. Two sources whose names differ
  only by their case are refused: they would make one artifact on a system that ignores case; so
  are two names the system at hand reads as one (an accent written as one character or as two). A
  source that changes while it is compiled fails the seal (`dev.test_shaders.sources_invalid`)
  and no package is kept: run the command again.
- **What a shader needs.** The table names, for each artifact, the capabilities of the device it
  needs: the first lines of comment of its source (a mark of the order of the bytes and the empty
  lines skipped) may hold `// t3dd-needs: <name>, <name>` (a lowercase letter, then lowercase
  letters, digits and `_`). A line that holds `t3dd-needs` and cannot be read so, or that lies
  past the head of the source, is refused (`dev.test_shaders.sources_invalid`): a need never goes
  unseen. Whether the engine knows a name is checked by the boundary when it reads the package,
  which refuses an artifact whose device lacks one.
- **`slangc`** is the path of `dev.test_shaders.slangc`; when it is empty, the one the variable
  `T3DD_SLANGC` names, either read from the root of the repository when it is relative; when
  neither names one, the first `slangc` of the `PATH`. A path named, by the setting or the variable, that
  is not a file fails the command (`dev.test_shaders.slangc_missing`). `xcrun` is the first of the
  `PATH`: without it, or without the tools of Metal of Xcode, the command fails and names it
  (`dev.test_shaders.compile_failed`).
- **Without Metal, or without `slangc` named nor found** (Linux, Windows, a Mac without the
  tool), it compiles nothing, passes, and says why in `skipped`: `not_apple` or `no_slangc`.

Its arguments: `force` (`false` by default), and `sources`, `target_dir` and `slangc` for a trial
by hand, which take the place of the settings of the same names. Its result:

```json
{
  "skipped": null,
  "package_dir": "<target>/t3dd-test-shaders",
  "trust_key": "<64 hexadecimal digits>",
  "slangc": "<path> <version>",
  "resealed": false,
  "artifacts": [{"source": "<path>", "bytes": "<count>", "hash": "<64 hexadecimal digits>"}],
  "shell_exports": "export T3DD_GPU_SHADER_TRUST_KEY=<key>\nexport T3DD_TEST_SHADERS=<package_dir>"
}
```

This is the shape only; the values are placeholders. When nothing was compiled, `shell_exports`
ends with a third line, a comment a shell passes over: `# skipped: <reason>`. `trust_key` is
empty only on a system without Metal where the key could not be drawn. Its event, `dev.test_shaders.sealed`, says
the count of the artifacts, whether the package was made again, the numbers of the version of
`slangc`, and why nothing was compiled (`skipped`: 0 the package is made, 1 no Metal, 2 no
`slangc`). It fails with `dev.test_shaders.compile_failed` when `slangc` refuses a source (its
message, the source), `dev.test_shaders.key_unreadable` when the folder or the file of the key is
unreadable, damaged or open to others, `dev.test_shaders.write_failed` when the package cannot be
written or its lock taken, `dev.test_shaders.target_dir_refused` when `dev.test_shaders.target_dir`
names no folder under the target directory, `dev.test_shaders.sources_invalid` when a source cannot be read or changed while it was compiled, two make one artifact,
or a line `// t3dd-needs:` is refused, `dev.test_shaders.slangc_missing` when the `slangc` named
is not a file, `dev.test_shaders.workspace_unreadable` when Cargo does not give the workspace,
and `dev.settings.project_file_invalid` when the project file does not read. Its dry run says
the sources it would compile, the folder of the package, and whether the key exists, and writes
nothing.

**The two variables.** `tools/check.sh` runs the command once, before the first step it runs
that takes the seal, evaluates the text of its field `shell_exports` (`--result-text`), reads
from it why nothing was compiled, and so exports for those steps `T3DD_GPU_SHADER_TRUST_KEY` (the public key) and `T3DD_TEST_SHADERS`
(the folder of the package). Every step takes it, named or by default, but those that build
nothing (`fmt`, `conformity`, `deny`, `advisories`), which never run it, and `release` and
`shipped-build`, which run without the two variables. What the seal says is shown as it comes.
When the seal fails, the steps that need it fail, each saying
`seal of the test shaders failed: <code>`, without being run; the others run. A variable read at
compile time that changes rebuilds the crates that read it: the steps all build under the same
key, so that none rebuilds them in turn.

**A `cargo test` by hand.** What follows arrives with the lot `metal-pont-dessin`, which makes
the boundary read the key and writes the first sealed tests: without the two variables, the
boundary is built once under an empty key and accepts no artifact; the sealed tests, ignored by
default, do not run, and run by their name with `--ignored` they say `skipped: no sealed test
shaders (run cargo xtask call dev.test_shaders.generate and export what it says)`. To run them,
take again the two lines of `shell_exports`.

**The editor and the examples** run by hand (`cargo run`) read the key from their shell: neither
this command nor `tools/check.sh` sets it for them.

## Check the shipped build: `dev.shipped_build.check`

```
cargo xtask call dev.shipped_build.check
```

It proves that no shipped program holds a test or an aid of the tests, the test pattern
excepted, and that none would trust the key of development of this machine. The shipped programs
are the programs of the workspace (the editor, the examples) but those `tools/hors-livre.tsv`
names as tooling. Before anything is built:

- the variable `T3DD_GPU_SHADER_TRUST_KEY` of its environment, which its builds inherit, must not
  hold the public key of development of this machine, read from its seed (see
  [Seal the test shaders](#seal-the-test-shaders-devtest_shadersgenerate)), never drawn: a shipped
  program built with it would trust every package this machine signs. The command fails with
  `dev.shipped_build.development_key` (status `1`); unset the variable, or set it to the key of
  the project. Another key, no variable or no seed passes.

Then each program is read alone, as it is shipped, by two proofs:

- the graph Cargo resolves for its build, `cargo tree --locked --package <program> --edges
  normal,build --target all`, holds no option of the tests the list names, but for an exception
  whose crate that asks is in the graph: what the build turns on once Cargo has joined the
  features of every crate of the program, not what one manifest writes;
- its own analysis in the release profile reads no file of a module of aids the list names. The
  command analyses the program alone, `cargo check --locked --release --package <program>`, in a
  build directory of its own under the target directory, the folder of the setting
  `dev.shipped_build.target_dir` (`target/shipped-check` by default), then reads the file of
  dependencies beside
  the metadata of each unit of the program: every source file the compiler read for it. The
  release profile sets the debug assertions, the features are those of the program alone, and
  every `cfg` is resolved before any code is made: these are the files of the shipped build,
  without making code nor linking. The files of build scripts and procedural macros, run while
  building, are not read; a library that only they take is read all the same, and an aid in it
  refused, on the side of caution: Cargo says which units they alone take only by an unstable
  option. Every file under the root of the workspace that bears the name of a module of the list,
  in the name of a folder or of the file, is told, wherever it lies: under the `src/` of a member,
  in another folder of a member (`build/`), or in a folder beside the members. A file under the
  folder of a member is a module of that member; any other is read by the lines of every crate
  only (`*/<module>`), as it may be of a third party. A file a build script made in the target or
  the build directory, under the root or set apart (`CARGO_TARGET_DIR`, `build.build-dir`), is
  read the same way, by what lies under its folder `out/` only, never by the folders Cargo lays
  out above it. Only a folder above the root of the workspace, or above a target or build
  directory, that bears the name of a module tells nothing. A unit of the program with no
  file of dependencies to read fails the command, never passes it. An aid inlined or renamed
  still sits in a file listed. The symbols are not read: the release profile strips them.

The build of the whole workspace, that of the step `release`, is not read: Cargo joins there the
features of every member, so that the reference backend the test pattern asks would be in the
editor too. An executable that asks features (`required-features`) its build by default does not
turn on is not read: it is named in `skipped`, and does not fail the command; but when no
shipped program has an executable read, the command fails (`dev.shipped_build.check_failed`):
it never passes on what it did not read.

The second proof reads the analysis for the machine that runs it only; the graph covers every
target.

Its result:

```json
{
  "passed": true,
  "programs": ["t3dd_editor"],
  "skipped": ["<program>: <executable> (needs <feature>, ...)"],
  "options": ["<program>: <crate>/<option>"],
  "files": ["<program>: <file> (<module>)"]
}
```

This is the shape only; the values are placeholders. `programs` names each program of which at
least one executable was read.

The command fails (`dev.shipped_build.tests_shipped`, status `1`) when a program holds an option
of the tests or a file of a module of aids, each named in the result;
`dev.shipped_build.check_failed` when a graph, an analysis or a file of dependencies cannot be
read, or reads empty: a graph without its program, a unit of a program without a file of
dependencies, a file of dependencies without its rule or without a source, shipped programs of
which none was read; or when `dev.shipped_build.target_dir` names no folder under the target
directory. It never touches the
build of the step `release`; what it analysed is taken again on the next run.

Its build directory (`target/shipped-check` by default, the setting
`dev.shipped_build.target_dir`) keeps the analysis of each unit for each set of sources and features it has
read: Cargo never removes an older one, so the folder grows as the features of the programs
change. It goes with `target/` (`cargo clean`), or alone with
`cargo clean --target-dir target/shipped-check` (the folder of the setting under `target/`); the
next run then analyses everything again, at
the cost of a cold run. Cargo itself never cleans a target directory: its collection of unused
files (`-Zgc`, `cargo clean gc`, still unstable; only `cache.auto-clean-frequency` is stable,
since Cargo 1.88) cleans only its global cache, under `CARGO_HOME`. Cleaning a target directory
is not in Cargo yet, only a goal of the Rust project for 2025 and 2026; a third-party tool,
`cargo-sweep`, removes its files by date. So the command does not prune the folder itself.

## List the crates a change concerns: `dev.changed_crates.list`

```
cargo xtask call dev.changed_crates.list
cargo xtask call dev.changed_crates.list --args '{"base": "HEAD~3"}'
```

It reads with git every file that differs between a base commit and the working tree, the files
git does not track yet but would included; a file renamed counts under its old name and its new
one. The base is `base`, any name git reads, or else the last commit `HEAD` shares with the
branch of the setting `dev.changed_crates.base_branch` (`develop`), given as `base_branch` too.
Then each file:

- under the folder of a member of the workspace touches that member, the deepest one when
  members nest; it enters the build of the crates that depend on that member, unless it lies in the
  `tests/`, `benches/` or `examples/` of the member;
- named by a literal path of `#[path]`, `include!`, `include_str!` or `include_bytes!` in the
  Rust files of a member outside its folder touches that member too, and so does a file that file
  names in turn: the code is read at each
  call, so a crate that starts to borrow a file of another is seen at once;
- under the path of an entry of `dev.changed_crates.read_by`, or matching it when the path
  holds a `*`, touches the member it names too: its tests read the file at run time, or through the
  crate that embeds it;
- anywhere else (the specs, the reports, a bench outside the workspace) touches no crate:
  `outside` lists the folders and the files of the root that hold such files, `docs/` apart.

The crates touched (`touched`) are those to test. The crates reached (`reached`) are those to
compile: the crates touched, and every member that depends on one whose build the change enters,
directly or through other members, with the members whose tests use one of those. A file read at
run time enters no build: it reaches its reader alone. `touched_libraries` are the crates touched
that have a library. `touched_with_features` are those whose tests a feature changes: the crates
touched that have a feature, and the crates touched that depend on one of these.
`touched_features_argument` and `reached_features_argument` turn on the
features of each list permitted on this system, as
[`dev.features.list`](#list-the-features-of-a-system-devfeatureslist) gives them for the
workspace.

When every file lies under a path of `dev.changed_crates.document_paths` (`docs/`, the rules of the
agents, the `README.md` of the repository) and touches no crate, `documents_alone` is set and no crate is listed. When a file lies under a path of
`dev.changed_crates.common_paths` (the root manifest, the lock, `deny.toml`, `.cargo/`, `.config/`,
`.github/`, `.gitignore`, `.gitattributes`, `tools/`, `xtask/`, the toolchain, the files of the
formatter and of the lints), `full_check_reason` names the file and its path: the full check is
needed before `develop`. `shell_exports` holds what `tools/check.sh` evaluates, as lines of a shell.
It changes nothing. It fails (`dev.changed_crates.read_failed`) when git or Cargo cannot be read;
an entry of `read_by` that names no member is refused (status `2`).

## Run steps of the checks: `dev.check.run`

```
cargo xtask call dev.check.run
cargo xtask call dev.check.run --args '{"steps": ["fmt", "crate-graph"], "tail_lines": 40}'
cargo xtask call dev.check.run --args '{"lot": true}'
cargo xtask call dev.check.run --args '{"base": "develop"}'
```

It runs `tools/check.sh` through `bash`, on every system, with its default steps, or those of
the check of a lot (read from the script, so that each event says how many there are), or the
`steps` named. It writes what
they say on standard error as it comes, and answers one entry per step: its `name`, whether it
`passed`, how long it took (`milliseconds`), and the last `tail_lines` lines it wrote
(`log_tail`; the setting `dev.check.tail_lines`). Each step that ends is the event `dev.check.step_done`. The
command fails (`dev.check.step_failed`, status `1`) when a step fails, or when the script
itself ends badly, stopped in the middle of a step. A step the script does not know is
refused (status `2`), and so is a word it would take for an option or for its help (one that
starts with `-`, or `help`): it would run no step; a dry run refuses the same words.
`tools/check.sh` stays the one list of the steps.

`lot` makes the run the check of a lot (`tools/check.sh --lot`, see
[Check a lot](#check-a-lot)); `base` names the commit the change is read from (`--base`), and
makes the run one too. A step the change does not concern ends with the line
`== <step>: skipped`: its entry has `skipped` set, and `passed` too.

The bash that runs the script is the setting `dev.check.shell`, given as the argument
`shell`, or by the project file. Its default, `auto`, is the first `bash` (`bash.exe` on Windows) of the `PATH`,
found by the tool itself and run by its whole path: Windows, left to search, would look in
its own system folder first, where `bash.exe` is the launcher of its Linux subsystem. A name
without a folder (`bash`) is looked for on the `PATH` the same way; a path is taken as it is.

That launcher (`bash` in `System32`, in `Sysnative`, the view of it a program of 32 bits has,
or in `WindowsApps`, the folder of the aliases of applications; its name read without its
extension, whatever the case) is never run:

- met on the `PATH`, it is skipped for the bash after it;
- when it is the only one, or no `bash` is on the `PATH`, the command is refused (status `3`,
  `command.unavailable`, `details.reason` = `shell_missing`), with a message that says
  whether it saw the launcher, and to install Git Bash or to name its bash with `shell`; a
  bash that does not start (a path that leads nowhere, a file the system does not run) is
  refused the same way; any other failure to start it (a machine out of processes or of open
  files, for instance) says nothing of the shell, and answers `command.internal`;
- named by its path, it is refused as an argument (status `2`), as an empty `shell` is.

A problem of the shell is never `dev.check.step_failed`: no step ran. Nor is a
`tools/check.sh` that cannot be read, or that lists no default steps: that comes before any
work, `command.internal`. A dry run refuses the same arguments, the `PATH` left aside.

## Run one ignored test: `dev.ignored_test.run`

```
cargo xtask call dev.ignored_test.run --args '{"package": "xtask", "test": "commands::tests::parity_dev_commands_reach_every_surface_of_the_tool"}'
```

Some tests are kept out of a plain `cargo test` (`#[ignore]`): they need a target the CI
installs, a tool of the profiler, or they belong to a step of their own. This command runs
one of them alone, `cargo test --package <package> --locked <cargo_args> -- --ignored
--exact <test>`, and fails (`dev.ignored_test.not_run`) unless that one test ran and passed:
a test renamed would otherwise leave its step passing with nothing run. `cargo_args` (a
list) goes before `--`: a target, features.

## Make the crates of the table: `dev.crate_skeleton.create`

```
cargo xtask call dev.crate_skeleton.create
cargo xtask call dev.crate_skeleton.create --args '{"crate": "t3dd_sky"}'
```

It makes the crates of `tools/crates.tsv` that do not exist yet, or the one named: a
manifest that names its work package, its layer and its design, and a library that says it
is empty until its design is validated. A crate whose manifest exists is never touched; the
command answers `unchanged` when it made nothing. The result lists the crates `created`.
After you add a crate to the table, write the map again with `dev.crate_map.generate`.

## Show the notifications in development: `dev.notification_bundle.create`

```
cargo xtask call dev.notification_bundle.create --args '{"release": true}'
cargo xtask call dev.notification_bundle.clear
```

macOS shows the notifications of a program that runs from an application bundle, never those of a bare
program. This command builds the editor and the tool `t3dd`, which connects an AI, has the editor write its bundle (`--app-bundle`) in the folder
`notification-bundle` of the target directory, signs it on this machine without an identity, and checks
the signature. It never opens the bundle and installs nothing. The result gives the `bundle` and the line
that opens it, `open`. The command answers `unchanged` when neither the editor nor the tool changed.
Close the editor opened from the bundle before you make it again: else macOS brings the old one back in
front.

`clear` removes that folder. What you allowed stays in the settings of the system, page Notifications. On
another system both commands are refused.

## Check the rules of the project: `conformity-check` and `dev.conformity.check`

```
cargo run --package conformity-check
cargo run --package conformity-check -- --section vocabulary --section 7
cargo run --package conformity-check -- --json
target/debug/conformity-check --threads 1
cargo xtask call dev.conformity.check --args '{"sections": ["gate"], "threads": 1}'
```

The check reads every file git lists in the repository that holds the current folder (what
`git ls-files` gives, the files git would add included, the files it ignores left out). Only the
`.gitignore` files of the repository hide a file: `.git/info/exclude` and the personal exclusions
of git hide none. It
compiles nothing of the repository, so it runs on a lot whose code does not build. It reads
the repository in one pass: each file is read once, given to every section that reads it, then
let go, so that its memory stays that of a few files, however large the repository grows. The
setting `dev.conformity.threads` says how many threads read the files: its default, `0`, is one
per core the machine has, read where it runs; give it as `--threads <count>` to the program, or
as the argument `threads` to the command. The settings `dev.conformity.files_per_batch` (how many
files a thread takes at a time) and `dev.conformity.header_stem_chars` (how many characters a name
needs before `.h` to be read as a C header) are given the same way: `--files-per-batch <count>`
and `--header-stem-chars <count>` to the program, `files_per_batch` and `header_stem_chars` to
the command. The program reads no file of settings: run alone, as the step `conformity` of
`tools/check.sh` runs it, it takes the defaults of the settings, not the values of
`settings/project.toml`, which the command reads. No project file gives
`dev.conformity.header_stem_chars`, which changes what the check finds: the step always takes its
default, and the command takes another value only from its argument, for a check by hand. It has
seven sections; without a section named, it
checks them all. Name a section by its name or its number.

| # | Name | What it refuses |
|:-:|------|-----------------|
| 1 | `provenance` | a C or C++ file, a file whose ending the project refuses, in any case; a symbolic link git follows, which the check would not read through, and a link that has taken the place of a file git follows. A link git does not follow is neither read nor refused |
| 2 | `languages` | a source file in a language other than Rust or Slang: Objective-C, Swift, Metal, WGSL, HLSL, GLSL and its stages, effects, and the scripting languages (Python, JavaScript, TypeScript, Ruby, Perl, Lua, PHP, PowerShell, the command files of Windows, the shells); `tools/check.sh` is the one script allowed. A Rust or Slang extension not in lower case. A `.mesh` or `.task` file whose first useful line is a version directive of a shading language |
| 3 | `documentation` | in `docs/`: a C, C++ or shader code block, a directive of C (`#include`), the name of a C, C++ or shader source file; in `docs/specs/`, a relative link to a file or a folder the repository does not hold. In every file: a local path under the home of a user, on macOS, Linux or Windows. An identifier with a one-letter prefix (a prefix, then a capital) in a design is a warning, to check by hand |
| 4 | `structure` | a design of `docs/specs/` without one of its required sections or one of the rows D1 to D16 of « Défauts évités »; a study of Trillion3D (`docs/references/trillion3d-*.md`) without its note `Notions, pas plafond (DEC-057)`, or with a former reference (the former name of the rule on Trillion3D, the former number of the duty to read it again in its head) |
| 5 | `gate` | code (Rust or Slang) in a crate of `crates/` whose design is missing or not `Statut : VALIDÉ` (the line counts only in the section « Validation » of the design); a row of `tools/crates.tsv` that names a design which does not exist, with code or not; a crate missing from `tools/crates.tsv`, listed twice, or whose manifest says another work package or design; a crate moved to `P0` outside the crates exempt from the gate. The table is the authority |
| 6 | `vocabulary` | a name the project never writes, in any text file and in any file or folder name; a second list is refused only in the code (Rust, Slang, TOML, and the files of the languages section 2 refuses) and in the user documentation; a third one only in the names of files, folders, packages and crates. The refusal says the file, the line and the column, never the name |
| 7 | `clean-code` | in all the Rust of the repository, outside the boundary crates of `tools/frontieres-autorisees.txt`: `unsafe` in any of its uses, `transmute`, an item `static mut`, a function of ours named `…_unchecked`, `UnsafeCell`, `mem::forget`, `ManuallyDrop`, raw pointers, `#[allow]` in any of its forms, `#[expect]` without `reason = "…"`, an `#[expect]` of a lint of the lists of the web (`clippy::disallowed_methods`, `clippy::disallowed_types`), or of a group that holds one (`clippy::all`, `clippy::style`), under no condition false on the web target, an `include!` or a `#[path]` aimed at a file that is not Rust, a file of Rust brought in from outside the repository, a file that does not read as Rust. A lint level lowered in a configuration of Cargo. A member of the workspace whose lints are not the workspace's alone; a project outside the workspace whose lints do not keep `unsafe_code` at `forbid` or `deny`; a byte order mark in front of a manifest. A boundary crate listed that does not exist. The origin of a setting (`origin = "…"`), a boundary crate included, that names a file `docs/….md` the repository does not hold |

The program writes each section, then `ok` or what it found, one line each: the file, the
line when the finding has one, what is wrong, and its identifier between brackets. With
`--json` it writes one object, `t3dd.conformity.v1`: `passed`, `files`, `threads` (the threads
that read them; the text says both on its last line), the `sections` with
their counts, and the `findings`, each with `section`, `severity`, `kind`, `file`, `line` (0
when it has none) and `message`. The command `dev.conformity.check` answers the same
findings in its envelope, `errors` and `warnings` apart, with `files` and `threads`, and fails
with `dev.conformity.violations` when there is an error. It fails with `dev.conformity.read_failed`
when the check cannot list the files, or when it stopped on a defect of the tool (a
`check-defect` in the result): the tool, not the repository, is then at fault. When the check
cannot run (no repository of git holds the current folder, git is missing), `--json` writes an
object `failed` with its `message`, beside `format`.

| Exit status | Meaning |
|-------------|---------|
| `0` | the repository conforms; warnings may remain |
| `1` | the repository breaks a rule, the check could not list its files, or it stopped on a defect of the tool (`check-defect`), unless the program is refused (`3`) |
| `2` | the command line was not understood, for instance a section that does not exist |
| `3` | refused: the program is older than its sources, and gives no verdict |

**While a measure holds the machine,** no compiler may run. Build the program once before
the measure (`cargo build --package conformity-check`), then run it straight from the build
folder, without Cargo, on one thread, so that it takes one core only from the bench:
`target/debug/conformity-check --threads 1`. It compares the fingerprint of the
sources it was built from with that of the sources present (`tools/conformity/`: its
manifest, its files of Rust under `src/`, its templates), which it reads in its pass, among the
files git lists: a file git ignores, a hidden file, or a file an editor leaves beside a source
(`x.rs~`, `x.md.orig`) is no source. If they differ, it refuses (`sources_changed`), names
the files that changed, and gives the command that builds it again, to run once the measure is
over.

**How it reads.** The names are compared as words: a line is cut at each character that is no
letter and no digit, around digits and at changes of case. Each word is compared, and each run of
two or three words that touch: glued, or cut by one `_` or one `-`, they are joined; cut by one
space, they keep it. A word that only holds the letters of a name passes. A manifest or a configuration of
Cargo is read as TOML: every form of a key is the same key (`[lints] workspace = true`,
`lints.workspace = true`, `lints = { workspace = true }`), what lies in a text is never a
header, and a table `workspace` in any form makes a workspace. The Rust is read as tokens:
comments and the text of literals are never code, a lifetime `'static` is no item, and the
tokens inside a macro are read like the rest; each attribute is read as a meta item, the
forms of `cfg_attr` unfolded. The file an `include!`, a `#[path]` or a `mod` brings in is read as
code, and those it brings in turn, at any depth, even when git ignores it or when it lies in a
boundary crate; one outside the repository is refused.

**Where the lists live.** The refused names and endings live in one file,
`tools/conformity/src/vocabulary_patterns.rs`, as fingerprints (SHA-256): the check never shows
them, and the repository never writes them. The maintainer keeps the list in clear. The
lists that state a rule of the maintainer (crates exempt from the gate, scripts allowed,
refused extensions, refused and reserved dependencies,
licence exclusions of the benches) live in `tools/conformity/src/maintainer_rules.rs`; only the
maintainer extends or shrinks them. The licences are the step `deny` of `tools/check.sh`, not
this check.

| Identifier | Section | What it says |
|------------|:-:|--------------|
| `c-or-cpp-file`, `refused-file`, `tracked-symlink` | 1 | a C or C++ file; a file whose ending the project refuses; a symbolic link git follows |
| `other-language`, `extension-case`, `shader-stage` | 2 | a file in another language; an extension of Rust or Slang not in lower case; a mesh or task stage written in another shading language |
| `cpp-code-block`, `c-include`, `cpp-source-path`, `local-path` | 3 | a code block of C, C++ or a shader in `docs/`; a directive of C that includes a file; the name of a C, C++ or shader source file; a local path in any file |
| `dead-link` | 3 | a relative link of a file of `docs/specs/` that aims at a file or a folder the repository does not hold, compared letter by letter |
| `dead-reference` | 3 | a name of a document (`….md`), in a text of `docs/` or on a line that is a comment (`.rs`, `.toml`, `.sh`, `.yml`, `.slang`), that leads to no file: a path under `docs/specs/` or `amendements/`, a numbered file, a file of `docs/regles/`, or the bare name of a design that left the repository; a former text cited by its number (the word `amendment` or `amendement`, then a number); and, right after the name of a file of `docs/specs/`, a `point` (in a parenthesis too) or a `line` (`ligne` too) whose number opens no point nor row of that file (the number of a title is the one of a section). Not read: a string of the code, a comment at the end of a line of code, the text of a link, another bare name, a number written on the line after the word `amendment` |
| `prefixed-identifier` | 3 | a warning: an identifier with a one-letter prefix in a design |
| `missing-section`, `missing-default-row`, `study-note-missing`, `study-stale-reference` | 4 | a required section; a row of the defaults to avoid; the note of a study; a former reference in a study |
| `crate-table-missing`, `crate-listed-twice`, `p0-not-exempt`, `crate-not-listed`, `manifest-disagrees`, `manifest-unreadable` | 5 | the table of the crates, and what the manifests say of each crate against it |
| `design-missing`, `design-not-validated` | 5 | code in a crate whose design is missing or not validated |
| `table-design-missing` | 5 | a row of the table of the crates names a design that does not exist, with code or not |
| `refused-name`, `refused-name-in-path` | 6 | a name the project never writes, in a text or in a file or folder name; among bytes that are no text, as in a font, a run shorter than 8 characters is no word |
| `refused-name-in-package`, `refused-name-in-crate-table` | 6 | a name refused only for things, given to a package or to a crate of `tools/crates.tsv` |
| `unsafe-code`, `transmute`, `static-mut`, `unchecked-function`, `unsafe-cell`, `mem-forget`, `manually-drop`, `raw-pointer`, `allow-attribute`, `expect-without-reason` | 7 | what gets around the compiler, one identifier each |
| `web-expectation-unguarded` | 7 | an expectation of a lint of the lists of the web, or of a group that holds one, that no condition of its attribute makes false on the web target: it would silence the refusal on the web itself. A condition is read for what it says of `wasm32-unknown-unknown` (its `target_arch`, `target_os` and `target_family`, the families `unix` and `windows`, `not`, `all`, `any`); a condition written on the item or on a module around it, rather than on the attribute, is not read, and the expectation is refused |
| `include-not-rust`, `path-not-rust`, `rust-unreadable` | 7 | an `include!` or a `#[path]` aimed at a file that is not Rust, or whose path is not written out; a file that does not read as Rust |
| `rust-outside-repository` | 7 | an `include!`, a `#[path]` or a `mod` that brings in a file of Rust from outside the repository |
| `lowered-lint`, `cargo-configuration-unreadable` | 7 | a lint level lowered in a configuration of Cargo; a configuration that is not TOML |
| `lints-not-inherited`, `own-lints`, `own-workspace-lints`, `bom-in-manifest`, `manifest-unreadable` | 7 | a member without the workspace's lints, or with lints of its own; a project outside the workspace whose lints let `unsafe` through; a byte order mark; a manifest that is not TOML |
| `origin-document-missing` | 7 | the origin of a setting names a file of Markdown under `docs/` that the repository does not hold |
| `unknown-boundary-crate` | 7 | a boundary crate listed that does not exist |
| `check-defect` | any | a section stopped on a defect of the tool on the file named, which it leaves unchecked; the other files are checked, and a program older than its sources still refuses. Without a file named, a thread of the check stopped outside a section: the files it read are left unchecked, and the program does not then judge whether it is older than its sources. Either way the check fails |

**Limits.**

- A local path whose user name holds spaces is refused when a separator or `:/` ends the name, or
  the closing quote that matches the one right before the path. Otherwise it passes: followed by
  plain words, by a `:` without a separator after it, by the address of a site, or by a quote that
  opened elsewhere.
- A route of a site that starts like a home folder is refused wrongly in two cases: the line holds
  a separator after several words, or the route opens a quote that closes after several words.
  Nothing tells it from a user name of several words.
- A finding in an attribute says the line of its `#`, even when the attribute spans several
  lines; a file that does not read as Rust says the line where the reading stopped.
- A dead link is looked for in the links written `[text](target)` only, outside the code. A link
  by reference (`[text][name]`), an address of a site, a path that starts with `/`, and the part
  after `#` are not checked. A name with spaces is written between `<` and `>`: `%20` is not
  decoded, and is refused wrongly.
- The document of an origin is looked for from the root of the repository, so an origin that
  names a document of another repository by a path that starts with `docs/` is refused wrongly.
  The section or the number that follows the path is not checked.
- A mesh or task stage written without a version directive passes (a file included by
  another may do without one), and a file of data that starts with such a directive is
  refused wrongly.
- A common word that is also a refused name is refused wrongly: write another word, or ask the
  maintainer to change the list.
- A name inside a longer word, or cut by another character than `_`, `-` and a space, passes.
- A submodule of git (another repository inside this one) is not read; the repository has
  none.
- What a macro takes first, whatever its delimiters (`m![…]`, `m!(…)`, `m! {…}`), is read as
  an attribute when it sets a lint level and its arguments are lint names or a reason: its
  name and its arguments, whatever follows them (`m![allow(dead_code); fn g() {}]`). An
  `allow`, reason or not, an `expect` without its reason, or a `cfg_attr` that holds one (a
  `path` to a file that is not Rust included) is refused, since the macro may make it an
  attribute. What a macro takes after a comma (`assert_eq!(a, expect(&b))`), or first with an
  expression for its arguments (`assert!(expect(&x))`), is read as a call and passes; so are
  brackets that follow no macro (an array, an index), and a negation after one of the keywords
  `if`, `while`, `match`, `return`, `break`, `in` and `yield` (`if !(…)`).
- A call that looks like a lint, given first to a macro, whatever follows it
  (`assert!(expect(x))`, `assert!(expect(x).is_some())`, `vec![allow(y); 3]`, with a function
  of that name whose arguments are bare names), is refused wrongly: nothing tells its names
  from the names of lints.
- The check catches what a reading of the files can see. A disguised translation is left to
  the review.

## Write the map of the crates: `dev.crate_map.generate`

```
cargo xtask call dev.crate_map.generate
```

It writes `docs/regles/16-decoupage-en-crates.md` from `tools/crates.tsv`: the crates by layer, then by
work package, with their design and their role, and the crates of each work package. Its fixed
text is the template `tools/conformity/templates/crate-map.md`: change the template, never the
map. The file is written only when it differs, through a file beside it renamed over it, so it
is never left half written; the version it replaces stays in the history of git. The command
answers `unchanged` when the map was already up to date. The work packages are those of the
briefs of the plan that git follows, `docs/specs/000-suivi/P<number><letters>-….md`, in the order of their
numbers, then of their letters: a work package added to the plan needs no change of the
generator. A work package without a brief, or a layer outside the six, is refused. The heading
of each layer is one constant, which the check of the crate graph reads too. When the map cannot
be made or written, the command fails with `dev.crate_map.generate_failed`.

## Run every check: `tools/check.sh`

```
tools/check.sh
```

One script runs every check of the workspace. Run it before you hand work over. A failed
step does not stop the others: the script runs them all, prints `== <step>: passed` or
`== <step>: FAILED` for each, and lists the failed steps at the end.

Every run ends with a table: each step, its result, and the seconds it took, so that you see
which step is slow. The seal of the test shaders and, for a lot, the reading of the change have
a line of their own. The last line is the whole run.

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
| `clippy-all-features` | lints, every feature permitted on this system on | `cargo clippy --workspace --all-targets $(cargo xtask call dev.features.list --result-text argument)` |
| `test` | tests, default features: every test but the documentation tests through `cargo-nextest`, each test in a process of its own, then the documentation tests | `cargo nextest run --no-tests=warn --workspace`, then `cargo test --doc --no-fail-fast --workspace` |
| `test-all-features` | tests, every feature permitted on this system on, without `xtask`, as `test` runs them | `cargo nextest run --no-tests=warn --workspace --exclude xtask $(cargo xtask call dev.features.list --result-text argument)`, then `cargo test --doc --no-fail-fast` with the same selection |
| `settings-no-default` | lints and tests of the settings as a shipped game builds them, without the files of the author: no other step builds them so; then their graph without options holds neither `toml_edit` nor `toml_parser` | `cargo clippy --all-targets`, then `cargo nextest run --no-tests=warn` and `cargo test --doc --no-fail-fast`, `--package t3dd_settings --no-default-features`; then `cargo xtask call dev.bare_graph.check` |
| `doc` | documentation of the workspace's crates, every feature permitted on this system on | `cargo doc --workspace --no-deps $(cargo xtask call dev.features.list --result-text argument)` |
| `profiling-full` | lints and tests of the profiler recording from the start: with every feature on, it records on demand | `cargo clippy --all-targets`, then `cargo test`, `--package t3dd_profiling --package p0-profilage --features p0-profilage/instrumentation`: the feature of the example turns on the profiler's, and runs the example's test of the exchange with a profiler |
| `command-parity` | the catalogue of the tooling follows the schema of the catalogue, and each command of the tooling is in it, in its help and in its gate; the tools of MCP, the manual of UTCP and the subcommands of the terminal `t3dd` follow the catalogue | `cargo xtask call dev.ignored_test.run` on the test `commands::tests::parity_dev_commands_reach_every_surface_of_the_tool` of `xtask`, then on `parity_mcp_schemas` of `t3dd_mcp`, then on `terminal::tests::parity_terminal` and `parity_terminal_to_catalog` of `t3dd_cli`, then on `parity_utcp` of `t3dd_utcp` |
| `settings-coverage` | the coverage of the settings (C-9), writing no report | `cargo xtask call dev.settings_coverage.check --arg write_report false` |
| `conformity` | rules of the project: provenance, languages, documentation, structure, validation gate, vocabulary, clean code | `cargo run --quiet --package conformity-check` |
| `deny` | licences, sources and bans of the dependencies | `cargo deny check bans licenses sources` |
| `crate-graph` | the rules of the crate graph | `cargo xtask call dev.crate_graph.check` |
| `bench-locks` | the lock of each project under `bench/`, outside the workspace, read with `--locked`, offline first: a lock left stale by a crate of the engine that gained a dependency fails, named with the command that writes it again; nothing is built | `cargo xtask call dev.bench.check --arg locks_only true` |
| `math-api` | no public signature of the maths crate names a library it wraps | `cargo xtask call dev.math_api.check` |
| `bridge-alloc` | the boundary crates and the realizations on them allocate nothing on the path of an image, without debug assertions; and, one test at a time, off the load of the whole suite: their medians and bounds of time, and the memory the card holds for the process; then, with the debug assertions the brake of the boundary needs, the bounds of time of a stop of the watcher of Metal waiting by slices: three tests on a host of Apple's systems (the line `host:` of `rustc -vV` names `apple`), none elsewhere, where the library of the realization of Metal is empty. The first command shows the output of every test, and fails on a line `skipped:` but the one of a machine without an adapter at the floor (`skipped: no adapter of this machine meets the floor`, read from `NO_ADAPTER_AT_THE_FLOOR`). On a host of Apple where the seal found no `slangc`, it leaves out `tests::draw::encoding_draws_allocates_nothing_once_warm` of the realization and `draw::tests::drawing_allocates_nothing_once_warm` of the boundary, which both read the package, and says so | `cargo test --profile bridge-alloc -p t3dd_metal_bridge -p t3dd_gpu_metal -- --ignored --test-threads=1 --show-output --skip ::by_hand:: --skip sealed_tests::`; then `cargo test -p t3dd_gpu_metal --lib -- --ignored --test-threads=1 tests::stop_in_slices::`, which must say "3 passed" on a host of Apple's systems and "0 passed" elsewhere |
| `sealed-draw` | the sealed tests of drawing of each crate the script lists in `sealed_crates`, each in a module `sealed_tests`, which read the package of the test shaders, under the validation of Metal (`MTL_DEBUG_LAYER=1`, set by the step): for each crate, their count N, listed, then their run one at a time, under the profile `test`, which must say "N passed" and no line `skipped:`; N is never written in the script, so a lot that adds a sealed test does not touch it. Where the seal compiled nothing (off Apple's systems, or `slangc` missing), nothing runs: the step says "sealed-draw: not run", why, then `== sealed-draw: skipped`; it never claims the tests ran. Each crate the script lists in `sealed_crates` must have sealed tests: on a host of Apple where the seal compiled, one with none fails the step. The list holds `t3dd_metal_bridge`, `t3dd_gpu_metal`, `t3dd_shader`, `t3dd_gpu_kernels` and `t3dd_shader_build`, the last with `--features=signing` | for each crate of the list: `cargo test -p <crate> --lib -- --ignored --list sealed_tests::`, then `MTL_DEBUG_LAYER=1 cargo test -p <crate> --lib -- --ignored --test-threads=1 --show-output sealed_tests::` |
| `hardcoded` | no value of behaviour written as a literal in the code of the engine, of the tooling, of the examples and of the benches but the fourteen preparatory ones, blocking | `cargo xtask call dev.hardcoded.check` |
| `release` | the release profile compiles, the bench targets of the crates linked too, without the key of development of the test shaders | `env -u T3DD_GPU_SHADER_TRUST_KEY -u T3DD_TEST_SHADERS cargo build --workspace --release`, then the same with `--bench '*'` when a crate has a bench target |
| `shipped-build` | no shipped program holds a test or an aid of the tests, the test pattern excepted, nor trusts the key of development of the machine: the graph Cargo resolves for each, then the files its own analysis in the release profile read | `env -u T3DD_GPU_SHADER_TRUST_KEY -u T3DD_TEST_SHADERS cargo xtask call dev.shipped_build.check` |
| `test-optimized` | the tests of the workspace compile in the optimised profile that keeps the debug assertions, behind which the test aids sit (`cargo test --profile test-optimized` runs them) | `cargo check --workspace --tests --profile test-optimized` |

Every step, named or by default, but `fmt`, `conformity`, `deny`, `advisories`, `release` and
`shipped-build`, takes the seal of the test shaders: the script runs
`cargo xtask call dev.test_shaders.generate` once, just before the first of them, and exports
`T3DD_GPU_SHADER_TRUST_KEY` and `T3DD_TEST_SHADERS` for them (see
[Seal the test shaders](#seal-the-test-shaders-devtest_shadersgenerate)). When the seal fails,
each of them fails, saying `seal of the test shaders failed: <code>`, without being run.

`deny` needs `cargo-deny`, found by Cargo itself, on the `PATH` or in its own folder of programs.
If it is missing, the step fails and prints the command that
installs the pinned version. To print that command:

```
tools/check.sh --cargo-deny-install
```

`test`, `test-all-features` and `settings-no-default` need `cargo-nextest`, found the same
way; the CI pins its version beside the one of `cargo-deny`. If it is missing, the step fails
and prints the command that installs it. To print that command:

```
tools/check.sh --cargo-nextest-install
```

`cargo-nextest` reads its settings from `.config/nextest.toml`: every test runs, after a failure
too; a test that runs longer than 30 seconds is said `SLOW` while it runs and listed again at
the end; after ten minutes it is stopped and fails; the programs of tests that open real windows
run one at a time, beside the other tests.

### Steps that run only when named

Nine steps are left out of a plain run:

| Step | What it checks | Why it is left out |
|------|----------------|--------------------|
| `advisories` | security advisories and yanked releases: `cargo deny check advisories` | it reads live data through the network, so it can fail without any change in your tree |
| `build-time-tool` | the build-time tool works from end to end | it builds a copy of the workspace three times and holds the machine |
| `bench` | the projects under bench/, outside the workspace: `cargo xtask call dev.bench.check` (format, lints of their manifests, lock, lints, tests, licences) | they are not in the workspace, and the loops of prep-maths need a link to the maths library of Trillion3D that only the bench command makes: a project without it is reported not verified and does not fail the step |
| `web-target` | `dev.target.check` with the selection `web`, then the test that shows the analysis refuses a crate that reads the clock or a file (`dev.ignored_test.run`) | it needs the `wasm32-unknown-unknown` target, which the tooling does not install: the CI installs it; on another machine, only where its installation is agreed, by `rustup target add`; a target that is missing is refused by its name |
| `mobile-targets` | `dev.target.check` with the selection `socle`, then the test that shows the compilation refuses a call of one system left unguarded; then `dev.target.check` with the selection `apple_mobile`, then the test that shows it refuses such a call, in a library as in its tests, and a warning of the analysis, and goes on past a crate that fails (`dev.ignored_test.run`); the four run, each whatever the others give (the tests compile witnesses of their own, so they run even when their selection fails on the workspace), and the step fails if one does, naming each part that failed (`socle`, `socle-test`, `apple_mobile`, `apple_mobile-test`) | it needs the phone targets, which the tooling does not install (the CI installs them; on another machine, only those whose installation is agreed, by `rustup target add`; a target that is missing is refused by its name), and, for the foundation, the C compiler and archiver of the Android kit, named by `CC_aarch64_linux_android` and `AR_aarch64_linux_android`, which the CI sets: without them, the part of the foundation says so and names both, and the part of iOS runs all the same |
| `profiler-capture` | in a build of the example of P0 that records on demand, a capture by `tracy-capture` started once the run is under way receives `frame` zones, and fewer than the run had: what came before the capture is not kept | it needs `tracy-capture` and `tracy-csvexport` on the PATH, which the tooling does not install |
| `frame-realtime` | first, its list of tests is counted against the tests the sources of `t3dd_frame` leave out of a plain run (`#[ignore]`), then compared name for name with those Cargo lists: a difference fails the step, before any test runs; then the tests of the frame conductor that bound a duration of real time (lots of steps on time under long images, the waits of the loop, the waiters), each alone; the ordinary tests prove the logic of the conductor in simulated time, and only this step shows the timing: the steps on time on a real machine, the master leaving its newest slot when its images come back late, the waiters keeping their deadlines | a loaded machine makes them fail for no fault of the code: run it on a machine at rest |
| `gpu-metal` | the conformance suite and the tests on the graphics card of the Metal realization and of its boundary (`cargo test -p t3dd_gpu_metal -p t3dd_metal_bridge`), under the validation layer of Metal (`MTL_DEBUG_LAYER=1`, set by the step); each test says "skipped" on a machine without an adapter at the floor, and off Apple's systems the crates are empty | the validation layer slows every call of Metal, and the step needs a Mac with a graphics card of Apple at the floor; it does not run in the CI |
| `build-settings` | the tests of each crate that reads a numeric build setting, every one of its build settings at the least value it admits, then at the most: `cargo xtask call dev.build_settings.check` | it builds those crates, and what their tests take, twice more, in a build directory of its own; the CI runs it in a job of its own |

`build-time-tool` runs `dev.build_time.measure` once for each measure, with one trial. Its
results are not measures. It builds in `$T3DD_BUILD_TIME_TOOL_DIR/build` and writes the
envelope of each measure in `$T3DD_BUILD_TIME_TOOL_DIR/results/<measure>.not-a-measure.json`. If the variable is not
set, the folder is `t3dd-build-time-tool` in the system's temporary folder. It runs the
three measures even when one fails, and says which ones failed and where their logs are.

### Choose steps

Name the steps you want. They run in the order given, and a named on-demand step runs too:

```
tools/check.sh fmt clippy
tools/check.sh advisories
tools/check.sh build-time-tool
tools/check.sh bench
tools/check.sh build-settings
tools/check.sh --help
```

`--help` lists every step with its command.

### Check a lot

```
tools/check.sh --lot
tools/check.sh --lot --base HEAD~3
tools/check.sh --lot clippy test
```

A lot passes this check once it is finished. It tests the crates the change touches. It only
compiles and analyses the crates that depend on them. The script reads the change once, at the
start, with
[`dev.changed_crates.list`](#list-the-crates-a-change-concerns-devchanged_crateslist): since
`--base <commit>`, by default since the last commit `HEAD` shares with `develop`. `--base` alone
makes the run the check of a lot. The script then says which crates it tests, and which it only
compiles.

| Step | When it runs | On what |
|------|--------------|---------|
| `conformity` | always | the whole repository |
| `fmt`, `hardcoded` | unless the change holds documents alone | the whole repository |
| `clippy`, `clippy-all-features` | when a crate is touched | the crates touched and those that depend on them, tests included |
| `test` | when a crate is touched | the crates touched |
| `test-all-features` | when a crate touched has a feature | the crates touched, all compiled together as for `test`, so that no dependency is compiled again. It plays the tests of those that have a feature and of those that depend on one of these, then the documentation tests |
| `settings-no-default`, `profiling-full`, `command-parity`, `math-api`, `bridge-alloc`, `sealed-draw` | when one of their crates is touched | what the step checks in a full check |

- `clippy-all-features` and `test-all-features` are skipped when their crates have no feature:
  the plain step does the same work.
- `command-parity` runs the tests of the crates touched among its three, and names the others.
- A file of the `tests/`, `benches/` or `examples/` of a crate compiles and tests that crate, not
  the crates that depend on it.
- A change of documents alone (`dev.changed_crates.document_paths`) compiles nothing of the
  engine and runs `conformity` alone. A page that a crate embeds or that its tests read is the
  exception: the run tests that crate. The script still builds the tooling, which reads the change.
- A file common to every crate (`dev.changed_crates.common_paths`) does not make the run the full
  check. The run says `full check needed before develop`, with the file, at its start and at its end.
- A change under `tools/` or `xtask/` tests `xtask`.
- The run says, at its start, where the files that touch no crate lie: no step tests them. A bench
  outside the workspace is one: check it with `tools/check.sh bench`.
- The run lists, at its end, the steps left to the full check.
- A step that does not run says why, then `== <step>: skipped`.
- The other steps belong to the full check: named with `--lot`, they are refused (status `2`).
- When the change cannot be read (a lot whose tooling does not compile), no step runs, and the
  script fails, after its table.

The full check, without `--lot`, runs once for all the lots that are ready, together on one
branch, before the push of `develop`, and before `main`. It alone runs the tests of the crates that
depend on those touched, and the tests of the tooling that read the whole repository.

### Keep the machine usable

The script lowers its priority, and that of every program it starts, by
`T3DD_CHECK_NICE` (`10`; `0` leaves it). Under Linux the default is `0`: a class of thread is a
niceness there, and a program without the right to raise it never leaves the one it inherits; the
scheduler would then run without its waited workers. When `CARGO_BUILD_JOBS` is unset, Cargo takes the
logical cores of the machine divided by `T3DD_CHECK_JOBS_DIVISOR` (`2`; one job at least), and
the tests take as many threads (`RUST_TEST_THREADS`, `NEXTEST_TEST_THREADS`), unless those are
set. The CI sets `T3DD_CHECK_JOBS_DIVISOR` to `1` and `T3DD_CHECK_NICE` to `0`: its machines
run nothing else.

With `T3DD_CHECK_SCCACHE=1`, `sccache` on the `PATH` and `RUSTC_WRAPPER` unset, the script sets
`RUSTC_WRAPPER` to `sccache`, a cache of compiled objects: it keeps the dependencies of the
registry; the crates of the workspace, built incrementally, go through it unchanged. It is off
by default. Two working trees share nothing through it, since their paths differ, unless the
server of `sccache` was started with every tree listed in `SCCACHE_BASEDIRS`; the variable given
to a build alone does nothing. `build-time-tool` and `bench` never run under it: they time
builds.

### In the CI

The CI calls this script one step at a time, so the command lines are written once. It
runs on a push to `main` and on a pull request.

| Steps | Where |
|-------|-------|
| `clippy`, `clippy-all-features`, `test`, `command-parity`, `settings-coverage`, `test-all-features`, `settings-no-default`, `doc`, `bridge-alloc`, `profiling-full`, `release`, `shipped-build`, `test-optimized`, `build-time-tool` | macOS, Linux and Windows |
| `sealed-draw` | macOS |
| `fmt`, `conformity`, `deny`, `crate-graph`, `math-api`, `hardcoded`, `advisories`, `web-target` | Linux |
| `mobile-targets` | macOS |
| `build-settings` | macOS, Linux and Windows, in a job of its own |

`bridge-alloc` says "skipped" and passes on the machines of the CI, which have no graphics card; the proof is held by the full check before a merge, on a machine that has one. On Linux and Windows its second command runs no test and must say "0 passed".
`sealed-draw` runs on macOS only: the machines of the CI have neither `slangc` nor a graphics card, so the step says why and is skipped; the proof is held by the full check on the machine of measure, where `slangc` is installed.
`advisories` runs in a job of its own, so a new advisory does not block the other steps.
`bench` does not run in the CI: it needs the machine of the maintainer. `profiler-capture` does
not run in the CI either: it needs the capture tools of Tracy. Nor does `frame-realtime`: the
machines of the CI are shared, and never at rest.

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

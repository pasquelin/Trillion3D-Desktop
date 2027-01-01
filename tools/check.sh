#!/usr/bin/env bash
# Every check of the workspace, in one place. What the lots put together pass before the push of
# develop is what the CI runs at each gate, with these differences:
#   - `advisories` runs only when named: it reads live data;
#   - `build-time-tool` runs only when named: it builds the workspace three times and
#     holds the machine;
#   - `bench` runs only when named, and only on the machine of the maintainer, never in
#     the CI: the loops of prep-maths read the maths library of Trillion3D, which only that
#     machine has;
#   - `web-target` and `mobile-targets` run only when named: they compile for targets the
#     tooling does not install: the CI installs them; on another machine, only those whose
#     installation is agreed are installed (`rustup target add`); a target that is missing is
#     refused by its name (DEC-142, DEC-211).
#     `mobile-targets` also needs, for the foundation, the C compiler and the archiver of
#     the Android kit, named by CC_aarch64_linux_android and AR_aarch64_linux_android, which
#     the CI sets; without them its part of the foundation says so, naming both, before it
#     compiles anything, and its part of iOS runs all the same;
#   - `profiler-capture` runs only when named, never in the CI: it needs the capture tools
#     of Tracy, which the tooling does not install;
#   - `frame-realtime` runs only when named, never in the CI: the tests of the conductor
#     that bound a duration of real time, played on a machine at rest (`002-boucle-d-image` A9,
#     point 34); a loaded machine would fail them for no fault of the code;
#   - `gpu-metal` runs only when named, never in the CI: the conformance suite and the tests on
#     the card of the realization of Metal, and those of its boundary, under the validation of
#     Metal (`MTL_DEBUG_LAYER=1`, set by its command), which slows every call; on a machine without
#     an adapter at the floor each test says "skipped", and off Apple's systems the crates are empty
#     (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md);
#   - `build-settings` runs only when named, in a job of its own in the CI: it builds the
#     crates that read a numeric build setting twice more, with what their tests take, in a
#     build directory of its own;
#   - the CI also runs on Linux and Windows, which only it sees.
# The CI calls this script step by step; it does not restate the command lines. A step that is
# not a command of Cargo is a call of a command of the tooling, `cargo xtask call dev.<name>`
# (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.8): this script is a list of steps, its logic is in Rust.
#
# Usage:
#   tools/check.sh              run the default steps; report at the end the ones that
#                               failed
#   tools/check.sh <step>...    run only the named steps, in the order given, on-demand
#                               steps included
#   tools/check.sh --lot [--base <commit>] [<step>...]
#                               the check of a lot: the steps of `lot_steps`, or those named among
#                               them, on the crates the change concerns alone. The change is read
#                               since <commit>, by default since the last commit HEAD shares with
#                               develop (`dev.changed_crates.list`)
#   tools/check.sh --help       list the steps
#   tools/check.sh --cargo-deny-install
#                               print the command that installs the pinned cargo-deny
#   tools/check.sh --cargo-nextest-install
#                               print the command that installs the pinned cargo-nextest
#
# A failed step does not stop the others. The exit status is 0 when every step run
# passed, 1 when one failed, 2 when the command line is not understood. Every run ends with a
# table: each step, its result, the seconds it took; the reading of the change and the seal of the
# test shaders have a line of their own.
#
# The check of a lot (the rule of the maintainer of 2026-12-21, AGENTS.md, « Contrôle à trois
# niveaux »): the crates touched are those that hold a file of the change, compile one, or whose
# tests read one. Their tests run, then again with the features of those that have some, for the
# crates these features change alone. The crates that depend on them
# are compiled and analysed, their tests included (`clippy`, `clippy-all-features`), never tested.
# The documentation of both is built (`doc`): a link breaks in the crate that writes it, or in one
# that names what the change removed or made private.
# A step tied to some crates runs when one of them is touched; `fmt`, `conformity` and `hardcoded`
# read the whole repository and run. A change of documents alone
# (`dev.changed_crates.document_paths`), none read by a crate, runs `conformity` alone. A step that
# does not run says why, then `== <step>: skipped`; the run says which files touch no crate, and
# which steps are left to the full check. A file common to every crate (`dev.changed_crates.common_paths`: the
# root manifest, the lock, tools/, xtask/...) does not make it the full check: the run says that the
# full check is needed before develop. That one, without `--lot`, runs once for the lots put
# together, before the push of develop, and before main.
#
# What the script reads from its environment, each with its default:
#   CARGO_BUILD_JOBS        the jobs of Cargo; unset, the logical cores of the machine divided
#                           by T3DD_CHECK_JOBS_DIVISOR, one at least, so that the machine stays
#                           usable. The tests take as many threads (RUST_TEST_THREADS,
#                           NEXTEST_TEST_THREADS), unless those are set
#   T3DD_CHECK_JOBS_DIVISOR 2; 1 takes every core (the CI)
#   T3DD_CHECK_NICE         10, the niceness the script and what it starts run at; 0 leaves it.
#                           0 under Linux: a class of thread is a niceness there, and a program
#                           without the right to raise it never leaves the one it inherits, so
#                           that the scheduler would lose its waited workers and its tests fail
#   T3DD_CHECK_SCCACHE      0; 1: when `sccache` is on the PATH and RUSTC_WRAPPER is unset, it
#                           wraps the compiler, a cache of compiled objects. Off by default: tried
#                           on 2026-12-21, it shares nothing between two working trees, whose paths
#                           differ, unless its server lists every tree in SCCACHE_BASEDIRS. Never
#                           for `build-time-tool` and `bench`, which time builds
#
# Written for the bash of macOS (3.2), of Linux, and Git Bash on Windows.

set -u

# The status the script exits with for a command line it does not understand: `xtask` reads it
# by its constant `SCRIPT_USAGE_STATUS`, which a test compares with this line.
usage_status=2

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit "$usage_status"

# Warnings are refused by Cargo itself (`build.warnings`), for every compiler it drives
# on the workspace's own crates (rustc, clippy and rustdoc) and, since Cargo 1.100 (the
# lints are stable there; Cargo's changelog notes the support in `build.warnings` as
# nightly-only in 1.98), for Cargo's own lints. Unlike RUSTFLAGS, it keeps the
# `rustflags` of .cargo/config.toml and does not change what is compiled.
export CARGO_BUILD_WARNINGS=deny

# The machine stays usable while a check runs (see the head of this file): a lower priority for
# the script and every program it starts, and, unless the caller chose them, half the logical
# cores for the jobs of Cargo and for the threads of the tests. The cores are read here, never
# supposed (DEC-142).
case "$(uname -s)" in
    Linux) check_nice="${T3DD_CHECK_NICE:-0}" ;;
    *) check_nice="${T3DD_CHECK_NICE:-10}" ;;
esac
if [ "$check_nice" != 0 ] && command -v renice >/dev/null 2>&1; then
    renice -n "$check_nice" -p "$$" >/dev/null 2>&1 || true
fi
jobs_divisor="${T3DD_CHECK_JOBS_DIVISOR:-2}"
case "$jobs_divisor" in
    ''|*[!0-9]*|0)
        printf 'T3DD_CHECK_JOBS_DIVISOR must be a whole number of 1 or more, not `%s`\n' \
            "$jobs_divisor" >&2
        exit "$usage_status" ;;
esac
if [ -z "${CARGO_BUILD_JOBS:-}" ]; then
    cores="$(getconf _NPROCESSORS_ONLN 2>/dev/null || nproc 2>/dev/null \
        || printf '%s' "${NUMBER_OF_PROCESSORS:-}")"
    case "$cores" in
        ''|*[!0-9]*) cores="$jobs_divisor" ;;
    esac
    jobs=$((cores / jobs_divisor))
    [ "$jobs" -ge 1 ] || jobs=1
    export CARGO_BUILD_JOBS="$jobs"
fi
# Only a count of jobs is a count of threads: Cargo also takes `default` and negative counts.
case "$CARGO_BUILD_JOBS" in
    ''|*[!0-9]*|0) ;;
    *)
        export RUST_TEST_THREADS="${RUST_TEST_THREADS:-$CARGO_BUILD_JOBS}"
        export NEXTEST_TEST_THREADS="${NEXTEST_TEST_THREADS:-$CARGO_BUILD_JOBS}" ;;
esac

# The cache of compiled objects, when asked (T3DD_CHECK_SCCACHE=1), sccache installed, and the
# caller set no wrapper of the compiler. It keeps the dependencies of the registry; the crates of
# the workspace, built incrementally, go through it unchanged. `wrapped_by_script` keeps it out of
# the steps that time builds.
wrapped_by_script=false
if [ -z "${RUSTC_WRAPPER:-}" ] && [ "${T3DD_CHECK_SCCACHE:-0}" = 1 ] \
    && command -v sccache >/dev/null 2>&1; then
    export RUSTC_WRAPPER=sccache
    wrapped_by_script=true
fi

# The steps a run without argument takes, in this order. They are what the lots put together
# pass before the push of develop: none of them depends on data that changes without a commit, but
# `bench-locks`, which reads the index of the registry through the network when the cache
# lacks an entry a bench needs (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `054-les-verrous-des-bancs-verifies-a-chaque-controle.md`, point 7).
default_steps="fmt clippy clippy-all-features test test-all-features settings-no-default doc profiling-full command-parity settings-coverage conformity deny crate-graph bench-locks math-api bridge-alloc sealed-draw hardcoded release shipped-build test-optimized"

# The steps the check of a lot takes, in this order (`--lot`): the lints and the documentation of
# the crates reached, the tests of the crates touched, the short steps tied to some crates, and those
# that read the whole repository without building the engine. The other steps belong to the full
# check.
lot_steps="fmt conformity hardcoded clippy clippy-all-features test test-all-features doc settings-no-default profiling-full command-parity math-api bridge-alloc sealed-draw"

# Steps that run only when named: `advisories`, `build-time-tool`, `web-target`,
# `mobile-targets` and `build-settings` each in a job of its own in the CI, `bench` never
# in the CI (see the head of this file). `advisories` reads live data, the advisory
# database and the registry, through the network: an advisory published on an unrelated
# dependency, or a tree without network, would block a lot. `build-time-tool` builds a
# copy of the workspace three times and holds the machine. `bench` checks the projects of bench/,
# outside the workspace (`dev.bench.check`); the loops of prep-maths read the maths
# library of Trillion3D, present on the machine of the maintainer only. `web-target` and
# `mobile-targets` need targets the tooling does not install, and `mobile-targets` the C
# compiler of the Android kit (see the head of this file). `profiler-capture` needs the
# capture tools of Tracy on the PATH. `frame-realtime` needs a machine at rest.
# `build-settings` builds the crates that read a numeric build setting twice more, at either
# bound.
on_demand_steps="advisories build-time-tool bench web-target mobile-targets profiler-capture frame-realtime gpu-metal build-settings"

# The steps that do not take the seal of the test shaders. Every other step, default or named,
# takes it: the seal runs once, just before the first of them a run asks, and its two variables
# are exported for them: `T3DD_GPU_SHADER_TRUST_KEY`, the public key of development of the
# machine, which the boundary reads at compile time, and `T3DD_TEST_SHADERS`, the folder of the
# sealed package the tests of drawing read (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`, point 5;
# `049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md`, point 9). Every step that builds takes the same key: a variable read at compile
# time that changes rebuilds the crates that read it, and a key turned on and off from one step to
# the next would rebuild them in turn. `fmt`, `conformity`, `deny` and `advisories` build nothing,
# and never wait for the seal, which builds the tooling: `conformity` runs on a lot that does not
# compile. `release` and `shipped-build` build in their own folders, without the two variables: a
# shipped build never trusts the key of development.
unsealed_steps="fmt conformity deny advisories release shipped-build"

# The crates whose sealed tests the step `sealed-draw` runs, each in a module `sealed_tests`. Each
# must have sealed tests: on a host of Apple where the seal compiled, such a crate with none fails
# the step, never passes it with nothing run. `metal-pont-dessin` wrote the first sealed tests and
# added `t3dd_metal_bridge`; `metal-dessin` adds `t3dd_gpu_metal`
# (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md`, point 16); `shader-L1` adds `t3dd_shader`
# (docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md, `002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md`); `noyaux-L1` adds
# `t3dd_gpu_kernels` (docs/specs/P3-rendu-3d-editeur-et-personnages/333-carte-graphique-noyaux-somme-prefixe-et-tri); `shader-build-L1` adds
# `t3dd_shader_build` (docs/specs/P3-rendu-3d-editeur-et-personnages/332-shaders-slang-compiles-pour-metal); `present-passe-finale` adds
# `t3dd_screen_pass` (docs/specs/P3-rendu-3d-editeur-et-personnages/335-affichage-passe-finale-en-sdr).
sealed_crates="t3dd_metal_bridge t3dd_gpu_metal t3dd_shader t3dd_gpu_kernels t3dd_shader_build t3dd_screen_pass t3dd_renderer"

# What a test of the card says, after `skipped: `, on a machine where no adapter meets the floor:
# read once from its one writing, `NO_ADAPTER_AT_THE_FLOOR`, so that the step `bridge-alloc` lets
# that skip alone pass (a machine of the CI has no card) and fails on any other.
no_card_skip="skipped: $(sed -n 's/^pub const NO_ADAPTER_AT_THE_FLOOR: &str = "\(.*\)";$/\1/p' \
    "$root/crates/t3dd_gpu/src/conformance/no_adapter.rs")"

# What the seal gave: empty until it ran, then `passed` or `FAILED`; the code of its failure; why
# it compiled nothing (`not_apple`, `no_slangc`), empty when it compiled, read from its result.
seal_state=""
seal_failure=""
seal_skipped=""

# The file of `mktemp` where the seal keeps what it says, while it runs; removed when the script
# ends, however it ends: a signal that comes while it is removed, a second Ctrl-C among them, is
# ignored, by the script and by `rm`, which takes this from it.
seal_said=""
trap 'trap "" HUP INT TERM; [ -z "$seal_said" ] || rm -f "$seal_said"' EXIT

# The measures `build-time-tool` runs, one trial each, as the argument `mode` of
# `dev.build_time.measure` names them. Their results are not measures.
build_time_measures="cold incremental no_change"

# The folder where `build-time-tool` builds (`build/`) and writes the envelopes of its
# measures (`results/<measure>.not-a-measure.json`); by default in the system's temporary
# folder.
# The CI sets it under the runner's temporary folder, to keep what it holds.
system_temporary="${TMPDIR:-/tmp}"
build_time_folder="${T3DD_BUILD_TIME_TOOL_DIR:-${system_temporary%/}/t3dd-build-time-tool}"

# The file that pins the versions of cargo-deny and of cargo-nextest, each written once there.
pinned_in=.github/workflows/ci.yml

# Prints the command that installs the version of the tool `$1` (a crate, `cargo-<command>`) the
# CI pins in its variable `$2`. The value may be written bare or between single or double
# quotes: one reading of the version.
tool_install_command() {
    local version
    version="$(sed -n "s/^[[:space:]]*$2:[[:space:]]*[\"']\{0,1\}\([0-9][0-9.]*\)[\"']\{0,1\}[[:space:]]*\(#.*\)\{0,1\}$/\1/p" \
        "$pinned_in" 2>/dev/null | head -1)"
    printf 'cargo install %s --version %s --locked\n' "$1" "${version:-<see $pinned_in>}"
}

# Prints the command that installs the cargo-deny version the CI pins.
cargo_deny_install_command() {
    tool_install_command cargo-deny CARGO_DENY_VERSION
}

# Prints the command that installs the cargo-nextest version the CI pins.
cargo_nextest_install_command() {
    tool_install_command cargo-nextest CARGO_NEXTEST_VERSION
}

# Fails, saying how to install it, when cargo-deny is missing. Cargo itself is asked: it also looks
# for its commands in its own folder of programs, which the PATH may not hold.
require_cargo_deny() {
    if ! cargo deny --version >/dev/null 2>&1; then
        printf 'cargo-deny is missing. Install the pinned version: %s\n' \
            "$(cargo_deny_install_command)" >&2
        return 1
    fi
}

# Fails, saying how to install it, when cargo-nextest is missing, asked of Cargo as cargo-deny is.
require_cargo_nextest() {
    if ! cargo nextest --version >/dev/null 2>&1; then
        printf 'cargo-nextest is missing. Install the pinned version: %s\n' \
            "$(cargo_nextest_install_command)" >&2
        return 1
    fi
}

# Runs the command given without the wrapper of the compiler the script set (sccache): the steps
# that time builds refuse a wrapper, and a cache would time nothing.
without_script_wrapper() (
    if [ "$wrapped_by_script" = true ]; then
        unset RUSTC_WRAPPER
    fi
    "$@"
)

# Runs every measure of the build-time tool with one trial, all of them even when one
# fails, and fails at the end if one failed. A failed measure keeps its logs, and says its
# reason on the error stream (`error: …`) as well as in its envelope.
build_time_tool() {
    local measure failed=""
    mkdir -p "$build_time_folder/results" || return 1
    for measure in $build_time_measures; do
        cargo xtask call dev.build_time.measure \
            --arg mode "$measure" --arg trials 1 --arg build_dir "$build_time_folder/build" \
            > "$build_time_folder/results/$measure.not-a-measure.json" \
            || failed="$failed $measure"
    done
    if [ -n "$failed" ]; then
        printf 'the build-time tool failed for:%s; logs under %s/build/*/logs\n' \
            "$failed" "$build_time_folder" >&2
        return 1
    fi
}

# Runs the cargo command given with every feature permitted on this system turned on, in
# place of `--all-features`: every feature, but those a manifest ties to other systems
# (DEC-117), as `dev.features.list` reads them. One argument, or none when the workspace
# has no feature. The list is read once per run, by the first step that needs it. Only the
# text is captured: when the command fails, its reason and its envelope go to the error
# stream, and the step says them.
permitted_features=""
permitted_features_read=false
with_permitted_features() {
    # In the check of a lot, those of the crates the step takes.
    if [ -n "$lot_scope" ]; then
        # shellcheck disable=SC2086 # one word, or none
        "$@" $taken_features
        return
    fi
    if [ "$permitted_features_read" = false ]; then
        permitted_features="$(cargo xtask call dev.features.list --result-text argument)" \
            || return 1
        permitted_features_read=true
    fi
    # shellcheck disable=SC2086 # one word, or none
    "$@" $permitted_features
}

# The argument of features `$1` without the options `test-support`. An aid of the tests calls those of
# other crates, whose options only the `[dev-dependencies]` of its user turn on, and `cargo doc`
# reads none: with a few crates taken, theirs alone would be on and the aids would not compile. The
# full check, which turns on the options of every crate, documents them.
without_test_aids() {
    local feature kept="" known="$1"
    case "$known" in
        --features=*) ;;
        *)
            printf '%s\n' "$known"
            return
            ;;
    esac
    known="${known#--features=},"
    while [ -n "$known" ]; do
        feature="${known%%,*}"
        known="${known#*,}"
        case "$feature" in
            */test-support | "") ;;
            *) kept="$kept,$feature" ;;
        esac
    done
    [ -z "$kept" ] || printf '%s\n' "--features=${kept#,}"
}

# The full recording of the profiler: with every feature on, `instrumentation-on-demand`
# is on too, and the `-all-features` steps only test the recording on demand
# (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md, §15.9). The feature of the example turns on the one of
# t3dd_profiling, and its own tests with it: the exchange with a profiler among them.
profiling_full() {
    cargo clippy --package t3dd_profiling --package p0-profilage --all-targets \
        --features p0-profilage/instrumentation \
        && cargo test --package t3dd_profiling --package p0-profilage \
            --features p0-profilage/instrumentation
}

# Lints, then tests, the settings as a shipped game builds them: without their default
# features, so without the files of the author; then their graph without options holds neither
# toml_edit nor toml_parser
# (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
# point 25). The other steps build every crate with its default features or with all of them: the
# code and the tests written for that build (`#[cfg(not(feature = "author-files"))]`) would never be
# checked.
# Then the three-way merge of the scenes without the engine, as the tool `t3dd` links it for git
# (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/014-decoupage-en-lots.md, L10): every
# other step builds it with the engine.
settings_no_default() {
    cargo clippy --package t3dd_settings --no-default-features --all-targets \
        && run_tests --package t3dd_settings --no-default-features \
        && cargo xtask call dev.bare_graph.check --arg package t3dd_settings \
            --arg refused toml_edit --arg refused toml_parser \
        && cargo clippy --package t3dd_scene --no-default-features --lib --test merge \
        && with_library=false run_tests --package t3dd_scene --no-default-features --test merge
}

# Runs the tests of the selection and options given: every test but the documentation tests by
# cargo-nextest, each test in a process of its own, the tests of all the selected crates at once
# (.config/nextest.toml says which are slow); then the documentation tests by `cargo test --doc`,
# which cargo-nextest does not run. Both build what `cargo test` builds, so neither compiles twice.
# These run after a failure of the others too, so that one failure hides no other.
# A selection with no library has no documentation test (`with_library` false, which
# `tests_on_crates` sets): the second command is left out, and said. `played_tests`, set by a step,
# is the filter of cargo-nextest that plays some of the tests built: a narrower selection would
# instead resolve other features for the dependencies, and compile them all again.
with_library=true
played_tests=""
run_tests() {
    require_cargo_nextest || return 1
    local result=0
    cargo nextest run --no-tests=warn "$@" ${played_tests:+-E "$played_tests"} || result=1
    if [ "$with_library" = false ]; then
        printf 'no crate tested has a library: no documentation test to run\n'
        return "$result"
    fi
    cargo test --doc --no-fail-fast "$@" || result=1
    return "$result"
}

# The crates a step that builds or tests the workspace takes: `--workspace`, or, in the check of a
# lot, `--package` for each crate of `taken_crates`, which the step sets with `taken_features`, the
# argument of their features; the crates of `left_out`, which the step sets too, stay out of the
# workspace (`--exclude`). Written into the array `selection`.
selection=()
taken_crates=""
taken_features=""
left_out=""
select_crates() {
    local crate
    selection=()
    if [ -z "$lot_scope" ]; then
        selection=(--workspace)
        for crate in $left_out; do
            selection+=(--exclude "$crate")
        done
        return 0
    fi
    for crate in $taken_crates; do
        selection+=(--package "$crate")
    done
}

# Runs `cargo <command>` (`$2`, after the word `cargo`) on the crates of `select_crates`, then the
# other arguments given.
on_crates() {
    local command="$2"
    shift 2
    select_crates
    cargo "$command" ${selection[@]+"${selection[@]}"} "$@"
}

# Runs `run_tests` on the crates of `select_crates`, then the other arguments given.
tests_on_crates() {
    local crate with_library=true
    select_crates
    if [ -n "$lot_scope" ]; then
        with_library=false
        for crate in $taken_crates; do
            case " $touched_libraries " in
                *" $crate "*) with_library=true ;;
            esac
        done
    fi
    run_tests ${selection[@]+"${selection[@]}"} "$@"
}

# Builds the workspace in the release profile, then links the bench targets of its crates, which no
# other step builds: the lints only read them. Cargo refuses a pattern of benches that names none,
# so its own list of the targets says whether there is one. In a shell of its own: the two variables
# of the seal are left out of it alone.
release() (
    unset T3DD_GPU_SHADER_TRUST_KEY T3DD_TEST_SHADERS
    cargo build --workspace --release || return 1
    metadata="$(cargo metadata --no-deps --format-version 1)" || return 1
    case "$metadata" in
        *'"kind":["bench"]'*) cargo build --workspace --release --bench '*' ;;
        *) printf 'release: no crate of the workspace has a bench target to link\n' ;;
    esac
)

# Runs the ignored test of the package `$1` whose whole path is `$2`, alone, and fails
# unless it ran (`dev.ignored_test.run`): a test renamed would otherwise leave its step
# passing with nothing run. More arguments of the call may follow (`--arg cargo_args <word>`).
# The values are passed as they are; the tool forms the arguments of the command.
run_ignored_test() {
    cargo xtask call dev.ignored_test.run --arg package "$1" --arg test "$2" "${@:3}"
}

# The crates the web target compiles, compiled and analysed for it; then the test that
# shows the analysis refuses a crate that reads the clock or a file.
web_target() {
    cargo xtask call dev.target.check --arg selection web \
        && run_ignored_test xtask features::tests::web_target_refuses_what_fails_on_the_web
}

# The libraries of the crates of the foundation compiled for the phone targets; then the crates
# of the engine that carry code of Apple's phone and tablet systems (the Metal layer among
# them), with their tests, compiled and analysed for iOS, then again with the options behind
# which such code sits. Each selection is followed by the test that shows it refuses a call
# of one system left unguarded. The four parts run, each whatever the others give: the part of
# iOS needs neither the Android kit nor the Android target, and the test of a selection runs on
# witnesses of its own, so it runs even when the selection fails on the workspace. The step
# fails at the end if one part failed, and names each one that did.
mobile_targets() {
    local failed=""
    cargo xtask call dev.target.check --arg selection socle \
        || failed="$failed socle"
    run_ignored_test xtask features::tests::phone_targets_refuse_an_unguarded_system_call \
        || failed="$failed socle-test"
    cargo xtask call dev.target.check --arg selection apple_mobile \
        || failed="$failed apple_mobile"
    run_ignored_test xtask features::tests::apple_mobile_target_refuses_an_unguarded_system_call \
        || failed="$failed apple_mobile-test"
    if [ -n "$failed" ]; then
        printf 'mobile-targets failed for:%s (a selection, or the test of a selection: -test)\n' \
            "$failed" >&2
        return 1
    fi
}

# The features of the example under which a capture by Tracy's tool, started once the run
# is under way, is checked: the recording on demand (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md, §15.9).
capture_features="p0-profilage/instrumentation,t3dd_profiling/instrumentation-on-demand"

# A capture by tracy-capture, started after the example of P0 has started, in a build that
# records on demand: it receives zones, fewer than the run had.
profiler_capture() {
    run_ignored_test p0-profilage capture_after_start::a_capture_started_after_the_start_receives_zones \
        --arg cargo_args --test --arg cargo_args run \
        --arg cargo_args --features --arg cargo_args "$capture_features"
}

# The tests of the conductor (lot frame-L2) that bound a duration of real time: the timing of
# the steps and of the waits on a machine at rest (`002-boucle-d-image` A9.34). The logic
# of the conductor is proven in simulated time by the ordinary tests (`l2_cases::simulated`);
# the master leaving its newest slot when its images come back late (A9.30) and the timing of the
# waiters, only here.
frame_realtime_tests="l2_cases::wakes::stage_faster_than_steps_keeps_its_rate
l2_cases::wakes::returned_lot_wakes_the_conductor_in_run
l2_cases::wakes::step_lots_do_not_wake_a_conductor_waiting_for_an_image
l2_cases::wakes::images_longer_than_their_period_never_delay_the_steps
l2_cases::wakes::a_stage_of_every_step_skips_nothing
l2_cases::wait::helper_sleep_waiter_wakes_early_and_on_time
l2_cases::wait::helper_sleep_waiter_without_a_free_helper_keeps_its_deadline
l2_cases::wait::a_conductor_without_a_free_helper_is_on_time
l2_cases::wait::sliced_helpers_keep_time_and_end_within_a_slice
l2_cases::wait::conductor_wake_within_budget_1_to_33_ms
l2_cases::wait::conductor_wake_never_drifts
l2_cases::settings::service_due_wakes_the_conductor_once"

# The mark that leaves a test out of a plain `cargo test`. Every test of t3dd_frame that carries
# it, whatever its reason, is one of `frame_realtime_tests`.
frame_realtime_mark='#[ignore'

# Runs each test of `frame_realtime_tests` alone, all of them even when one fails, and fails
# at the end if one failed or did not run. First, the list must count as many tests as the
# sources of t3dd_frame carry marks, then hold the very names Cargo lists as left out of a plain
# run, each once: a test marked and left out of the list, or written twice in it, would leave one
# that runs nowhere.
frame_realtime() {
    local test failed="" listed marked names written
    listed=$(($(printf '%s\n' "$frame_realtime_tests" | wc -l)))
    marked=$(($(grep -rF "$frame_realtime_mark" crates/t3dd_frame | wc -l)))
    if [ "$listed" -ne "$marked" ]; then
        printf 'frame_realtime_tests lists %s tests, the sources of t3dd_frame mark %s\n' \
            "$listed" "$marked" >&2
        return 1
    fi
    names="$(cargo test --package t3dd_frame --all-targets -- --ignored --list)" || return 1
    names="$(printf '%s\n' "$names" | sed -n 's/: test$//p' | LC_ALL=C sort)"
    written="$(printf '%s\n' "$frame_realtime_tests" | LC_ALL=C sort)"
    if [ "$names" != "$written" ]; then
        printf 'frame_realtime_tests does not list the tests t3dd_frame marks. Listed:\n%s\nMarked:\n%s\n' \
            "$written" "$names" >&2
        return 1
    fi
    for test in $frame_realtime_tests; do
        run_ignored_test t3dd_frame "$test" --arg cargo_args --test --arg cargo_args l2_conductor \
            || failed="$failed $test"
    done
    if [ -n "$failed" ]; then
        printf 'the real-time tests of the conductor failed:%s\n' "$failed" >&2
        return 1
    fi
}

# The parity of the commands of the tooling: the catalogue follows its schema
# (crates/t3dd_command/schema/catalog-v1.schema.json), each command is in it, in its help and
# in its gate (criterion C-8; docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.8, request D2). The parity tests of the
# surfaces of the tool `t3dd` join this list with the lots that write them. The check of a lot runs
# those of the crates touched: each crate alone compiles its dependencies again.
command_parity() {
    if parity_wanted xtask; then
        run_ignored_test xtask commands::tests::parity_dev_commands_reach_every_surface_of_the_tool \
            || return 1
    fi
    if parity_wanted t3dd_mcp; then
        run_ignored_test t3dd_mcp parity_mcp_schemas --arg cargo_args --test --arg cargo_args surface \
            || return 1
    fi
    if parity_wanted t3dd_cli; then
        run_ignored_test t3dd_cli terminal::tests::parity_terminal --arg cargo_args --lib \
            && run_ignored_test t3dd_cli parity_terminal_to_catalog --arg cargo_args --test --arg cargo_args terminal \
            || return 1
    fi
    if parity_wanted t3dd_utcp; then
        run_ignored_test t3dd_utcp parity_utcp --arg cargo_args --test --arg cargo_args manual
    fi
}

# Whether the parity tests of the crate `$1` run: always in a full check, in the check of a lot when
# it is touched; says so when they do not.
parity_wanted() {
    [ -n "$lot_scope" ] || return 0
    case " $touched_crates " in
        *" $1 "*) return 0 ;;
    esac
    printf 'command-parity: the tests of %s not run, the change does not touch it\n' "$1"
    return 1
}

# Writes each line read on the error stream too, once whole, so that what a step reads is shown.
# Never `tee /dev/stderr`: under Windows that name is of no file when the error stream is a pipe.
shown_too() {
    local line
    while IFS= read -r line || [ -n "$line" ]; do
        printf '%s\n' "$line"
        printf '%s\n' "$line" >&2
    done
}

# The lines read that say a skip, `skipped:`, for another reason than `no_card_skip`; succeeds when
# there is one. The reason is read from the first `skipped:` of the line to its end, wherever it
# starts: a test program with its own harness writes it after the name of the test (request 142).
skips_but_no_card() {
    ADMITTED="$no_card_skip" awk '
        {
            at = index($0, "skipped:")
            if (at && substr($0, at) != ENVIRON["ADMITTED"]) { print; found = 1 }
        }
        END { exit !found }'
}

# Whether the two tests of allocation of a window in full screen passed, in `$1`, what
# `window_buttons` printed on a host of Apple. Where `T3DD_WINDOW_LOOP_TESTS` does not ask them, 0,
# and said: they would put a window over the work of the person at the machine.
full_screen_allocations_ran() {
    if [ "${T3DD_WINDOW_LOOP_TESTS:-}" != 1 ]; then
        printf '%s %s\n' 'bridge-alloc: NOT RUN: full_screen_head_second_call_allocates_nothing and' \
            'full_screen_head_signs_allocate_nothing, which open a window in full screen: nothing was'
        printf '%s %s\n' 'bridge-alloc: measured of them here; the CI runs them, or set' \
            'T3DD_WINDOW_LOOP_TESTS=1 on a machine whose screen nobody uses'
        return 0
    fi
    if ! printf '%s\n' "$1" | grep '^test result: ok\. 2 passed' >/dev/null; then
        printf '%s %s\n' 'bridge-alloc: T3DD_WINDOW_LOOP_TESTS=1 asks the two tests of allocation of a' \
            'window in full screen, and they did not both run' >&2
        return 1
    fi
}

# The boundary crates and the realizations on them, one test at a time: first without the debug
# assertions (profile `bridge-alloc`), then the bounds of time of a stop in slices of the
# realization of Metal, which need them for the brake of the boundary (profile `dev`; the
# option `hold-on-gpu`, docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md): the first build does not hold
# their module, so the two commands never play a test twice. The second fails unless its three
# tests ran and passed, as `run_ignored_test` does for one test: a module renamed would otherwise
# leave the step passing with nothing run. Those three tests exist only on a host of Apple's
# systems (the line `host:` of `rustc -vV`, read once, names `apple`): off them the library of
# the realization of Metal is empty, and the second command must pass saying "0 passed"
# (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md). Its output is echoed line by line. The first leaves
# out every test under a module named `by_hand`: the measures, ignored too, run by their name
# alone, never by a check; and every test under a module named `sealed_tests`, which the step
# `sealed-draw` runs, so that no test runs twice. It shows the output of every test
# (`--show-output`), and, like `sealed-draw`, fails on a line `skipped:`: a test that read no
# package never passes the step without having run (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md). The
# one skip it lets pass is `no_card_skip`, a machine without an adapter at the floor, as the
# machines of the CI are. On a host of Apple where the seal found no `slangc`, the two tests of
# the allocations of the drawing, which read the package (`encoding_draws_allocates_nothing_once_warm`
# of the realization, `drawing_allocates_nothing_once_warm` of the boundary), are left out, and
# said. The two tests of `window_buttons` open a window in full screen: they run where
# `T3DD_WINDOW_LOOP_TESTS=1` asks the tests that open one, as on the machines of the CI, and must
# pass there; elsewhere the step says that they did not run.
bridge_alloc() {
    local host expected_passed=0 output
    local -a without_package=()
    host="$(rustc -vV | sed -n 's/^host: //p')"
    if [ -z "$host" ]; then
        printf 'bridge-alloc: the line `host:` of `rustc -vV` could not be read\n' >&2
        return 1
    fi
    case "$host" in
        *apple*) expected_passed=3 ;;
    esac
    if [ "$seal_skipped" = no_slangc ]; then
        printf '%s %s\n' 'bridge-alloc: encoding_draws_allocates_nothing_once_warm not run,' \
            'slangc is missing on this Apple host (install it, or set dev.test_shaders.slangc)'
        printf '%s %s\n' 'bridge-alloc: drawing_allocates_nothing_once_warm not run,' \
            'slangc is missing on this Apple host (install it, or set dev.test_shaders.slangc)'
        without_package=(
            --skip tests::draw::encoding_draws_allocates_nothing_once_warm
            --skip draw::tests::drawing_allocates_nothing_once_warm
        )
    fi
    output="$(
        set -o pipefail
        cargo test --profile bridge-alloc -p t3dd_metal_bridge -p t3dd_gpu_metal -- --ignored \
            --test-threads=1 --show-output --skip ::by_hand:: --skip sealed_tests:: \
            ${without_package[@]+"${without_package[@]}"} 2>&1 | shown_too
    )" || return 1
    if printf '%s\n' "$output" | skips_but_no_card; then
        printf 'bridge-alloc: a test was skipped for another reason than no card at the floor\n' >&2
        return 1
    fi
    output="$(
        set -o pipefail
        cargo test --profile bridge-alloc -p t3dd_platform --test window_buttons -- --ignored \
            --test-threads=1 --show-output 2>&1 | shown_too
    )" || return 1
    case "$host" in
        *apple*) full_screen_allocations_ran "$output" || return 1 ;;
    esac
    (
        set -o pipefail
        cargo test -p t3dd_gpu_metal --lib -- --ignored --test-threads=1 tests::stop_in_slices:: 2>&1 \
            | shown_too | grep "^test result: ok\. $expected_passed passed" >/dev/null
    )
}

# Whether the step `$1` takes the seal of the test shaders: every step but `unsealed_steps`.
needs_seal() {
    case " $unsealed_steps " in
        *" $1 "*) return 1 ;;
    esac
    return 0
}

# Seals the test shaders once (`dev.test_shaders.generate`), in one call: the text of its field
# `shell_exports` (`--result-text`), the two lines `export` of the folder of the package and of
# the public key, each value quoted for a shell by the tooling, is evaluated here, never parsed;
# its third line, when nothing was compiled, a comment `# skipped: <reason>`, gives the reason.
# What the call says on its error stream is shown as it comes and kept in a file of `mktemp`,
# which the trap of the script removes whatever happens: a failed call writes its envelope there,
# whose code, a word of letters, dots and `_`, is kept in `seal_failure`. The key is empty only on
# a system without Metal where it could not be drawn, which signs nothing.
seal_test_shaders() {
    local status exports
    # A signal between the making of the file and the writing of its name would leave it behind:
    # ignored for that moment.
    trap '' HUP INT TERM
    seal_said="$(mktemp "${system_temporary%/}/t3dd-seal.XXXXXX")"
    status=$?
    trap - HUP INT TERM
    if [ "$status" -ne 0 ]; then
        seal_said=""
        seal_failure="no temporary file for what the seal says"
        return 1
    fi
    # Its output is captured through the descriptor 3; its error stream goes through `tee`, shown
    # and kept; `pipefail` gives the status of the call, not that of `tee`, which ends before the
    # capture does, so that the file is whole when it is read. `tee` writes through the descriptor 4,
    # opened here: given the name, a `tee` that starts after a signal ended the script would make
    # again the file its end just removed.
    exec 4>"$seal_said"
    exports="$(
        set -o pipefail
        { cargo xtask call dev.test_shaders.generate --result-text shell_exports 2>&1 1>&3 \
            | tee /dev/fd/4 >&2; } 3>&1
    )"
    status=$?
    exec 4>&-
    if [ "$status" -ne 0 ]; then
        # The code of the error, the one member `code` of the envelope, wherever it lies in it: a long
        # envelope is indented over several lines, a space after each `:`.
        seal_failure="$(sed -nE 's/.*"code": ?"([a-z_.]+)".*/\1/p' "$seal_said" | head -n 1)"
        if [ -z "$seal_failure" ]; then
            seal_failure="code unreadable (status $status); what it said ends with: \
$(tail -c 300 "$seal_said")"
        fi
        rm -f "$seal_said"
        seal_said=""
        return 1
    fi
    rm -f "$seal_said"
    seal_said=""
    seal_skipped="$(printf '%s\n' "$exports" | sed -n 's/^# skipped: \([a-z_]*\)$/\1/p')"
    unset T3DD_GPU_SHADER_TRUST_KEY T3DD_TEST_SHADERS
    eval "$exports"
    if [ -z "${T3DD_TEST_SHADERS:-}" ]; then
        seal_failure="the folder of its package could not be read"
        return 1
    fi
    if [ -n "$seal_skipped" ]; then
        printf 'test shaders: nothing compiled (%s); the key is exported all the same\n' \
            "$seal_skipped"
    fi
}

# Runs the seal before the first step that needs it, once; fails for every step that needs it when
# it failed.
sealed_for_steps() {
    local started="$SECONDS"
    if [ -z "$seal_state" ]; then
        seal_state=FAILED
        seal_test_shaders && seal_state=passed
        add_duration "(seal of the shaders)" "$seal_state" "$started"
    fi
    [ "$seal_state" = passed ]
}

# Says that the step `$1` does not run, for `skip_reason`.
say_skipped() {
    printf '%s: not run, %s\n' "$1" "$skip_reason"
    printf '== %s: skipped\n' "$1"
    add_duration "$1" skipped "$SECONDS"
}

# Whether the step `$1` finds the package it reads: `sealed-draw` alone cannot run without the test
# shaders compiled; `skip_reason` then says why none were.
sealed_package_there() {
    [ "$1" = sealed-draw ] || return 0
    case "$seal_skipped" in
        '') return 0 ;;
        not_apple) skip_reason="no test shader is compiled off Apple's systems" ;;
        no_slangc)
            skip_reason="slangc is missing on this host (install it, or set dev.test_shaders.slangc)" ;;
        *) skip_reason="no test shader is compiled ($seal_skipped)" ;;
    esac
    return 1
}

# The sealed tests of drawing, ignored by default, under the profile `test` with its debug
# assertions: for each crate of `sealed_crates`, the count N of its tests under `sealed_tests::`,
# listed with `--ignored`, then their run, one at a time, under the validation of Metal
# (`MTL_DEBUG_LAYER=1`), which must say "N passed" and no line `skipped:`. N is never written
# here: a lot that adds a sealed test does not touch this script.
# Where the seal compiled nothing, off Apple's systems or without `slangc`, the step is said skipped,
# with its reason (`sealed_package_there`): it never claims that the tests ran (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`, point 6).
sealed_draw() {
    local crate listed count output status features
    for crate in $sealed_crates; do
        # The build of the shaders draws only with its packages signed, an option of its own.
        features=""
        [ "$crate" = t3dd_shader_build ] && features="--features=signing"
        listed="$(cargo test -p "$crate" $features --lib -- --ignored --list sealed_tests::)" || return 1
        count="$(printf '%s\n' "$listed" | grep -c ': test$')"
        if [ "$count" -eq 0 ]; then
            printf 'sealed-draw: %s must have sealed tests, and has none\n' "$crate" >&2
            return 1
        fi
        output="$(env MTL_DEBUG_LAYER=1 cargo test -p "$crate" $features --lib -- --ignored \
            --test-threads=1 --show-output sealed_tests:: 2>&1)"
        status=$?
        printf '%s\n' "$output"
        if [ "$status" -ne 0 ] \
            || ! printf '%s\n' "$output" | grep -q "^test result: ok\. $count passed"; then
            printf 'sealed-draw: %s: its %s sealed tests did not all pass\n' "$crate" "$count" >&2
            return 1
        fi
        if printf '%s\n' "$output" | grep -q 'skipped:'; then
            printf 'sealed-draw: %s: a sealed test was skipped\n' "$crate" >&2
            return 1
        fi
    done
}

# Describes the step `$1` when `$2` is `describe`; runs it when `$2` is `run`.
# Returns 3 for an unknown step.
step() {
    local name="$1" action="$2" description shown="" crate
    case "$name" in
        fmt)
            description="format of every crate"
            set -- cargo fmt --all --check ;;
        clippy)
            description="lints, default features"
            shown="cargo clippy --workspace --all-targets"
            taken_crates="$reached_crates"
            set -- on_crates cargo clippy --all-targets ;;
        clippy-all-features)
            description="lints, every feature permitted on this system on (the profiler client, in C++, among them)"
            shown="cargo clippy --workspace --all-targets \$(cargo xtask call dev.features.list --result-text argument)"
            taken_crates="$reached_crates"
            taken_features="$reached_features"
            set -- with_permitted_features on_crates cargo clippy --all-targets ;;
        test)
            description="tests, default features: cargo-nextest, then the documentation tests"
            shown="cargo nextest run --no-tests=warn --workspace; then cargo test --doc --no-fail-fast --workspace"
            taken_crates="$touched_crates"
            set -- tests_on_crates ;;
        test-all-features)
            # `xtask` has no feature: its suite would only run a second time.
            description="tests, every feature permitted on this system on, without xtask: cargo-nextest, then the documentation tests"
            shown="cargo nextest run --no-tests=warn --workspace --exclude xtask \$(cargo xtask call dev.features.list --result-text argument); then cargo test --doc --no-fail-fast with the same selection"
            # In the check of a lot, built with the crates of the step `test`, so that no dependency
            # is compiled again; only the tests a feature changes are played.
            taken_crates="$touched_crates"
            taken_features="$touched_features"
            left_out=xtask
            played_tests=""
            for crate in $touched_with_features; do
                played_tests="$played_tests${played_tests:+ + }package(=$crate)"
            done
            set -- with_permitted_features tests_on_crates ;;
        settings-no-default)
            description="lints and tests of t3dd_settings without its default features (a shipped game: no file of the author), then its graph without options; lints and tests of the merge of t3dd_scene without the engine"
            shown="cargo clippy --all-targets, then cargo nextest run --no-tests=warn and cargo test --doc --no-fail-fast, --package t3dd_settings --no-default-features; then cargo xtask call dev.bare_graph.check (t3dd_settings; toml_edit, toml_parser refused); then cargo clippy --lib --test merge and cargo nextest run --test merge, --package t3dd_scene --no-default-features"
            set -- settings_no_default ;;
        doc)
            description="documentation of the workspace's crates, every feature permitted on this system on, warnings refused"
            shown="cargo doc --workspace --no-deps \$(cargo xtask call dev.features.list --result-text argument)"
            taken_crates="$reached_crates"
            taken_features="$(without_test_aids "$reached_features")"
            set -- with_permitted_features on_crates cargo doc --no-deps ;;
        profiling-full)
            description="lints and tests of the profiler recording from the start (instrumentation alone)"
            shown="cargo clippy --all-targets, then cargo test, --package t3dd_profiling --package p0-profilage --features p0-profilage/instrumentation"
            set -- profiling_full ;;
        conformity)
            # The binary of the conformity package, which depends on nothing of the engine: it
            # runs on a lot that does not compile (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md, §15.7). The
            # licences are the step `deny`.
            description="rules of the project: provenance, languages, documentation, structure, validation gate, vocabulary, clean code"
            set -- cargo run --quiet --package conformity-check ;;
        deny)
            description="licences, sources, bans of the dependencies (deny.toml)"
            set -- cargo deny check bans licenses sources ;;
        advisories)
            # Reads live data: it can fail without any commit. See the CI workflow.
            description="security advisories and yanked releases (live data)"
            set -- cargo deny check advisories ;;
        crate-graph)
            description="rules of the crate graph: layers, cycles, modules, domains, platform features, dependencies, games, compiler"
            set -- cargo xtask call dev.crate_graph.check ;;
        bench-locks)
            # The part of `dev.bench.check` on the locks alone: nothing built, no cargo-deny, so a
            # default step, which `bench` is not (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `054-les-verrous-des-bancs-verifies-a-chaque-controle.md`).
            description="the lock of each project of bench/, outside the workspace, read with --locked (offline first): a stale lock is named with the command that writes it again; a project without its link to the maths library of Trillion3D is not verified"
            set -- cargo xtask call dev.bench.check --arg locks_only true ;;
        math-api)
            description="no public signature of the maths crate names a library it wraps (glam, wide, ultraviolet)"
            set -- cargo xtask call dev.math_api.check ;;
        hardcoded)
            # Blocking from its entry (DEC-108, DEC-224): no argument, so the values of the
            # project, versioned and reviewed (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.4).
            description="no value of behaviour written as a literal under the paths of dev.hardcoded.paths (the engine, the tooling, the examples, the benches but the fourteen preparatory ones of dev.hardcoded.excluded_paths), the tests left out"
            set -- cargo xtask call dev.hardcoded.check ;;
        settings-coverage)
            description="coverage of the settings (C-9): the test settings_coverage of t3dd_settings alone, built as the step test-all-features builds the workspace, the games checked by the tool t3dd once a game and the tool exist, the constants of settings joined; no report written, the result holding what it holds"
            shown="cargo xtask call dev.settings_coverage.check --arg write_report false; its test: cargo test --locked --workspace --exclude xtask \$(cargo xtask call dev.features.list --result-text argument) --test commands_coverage -- --ignored --exact settings_coverage --show-output"
            set -- cargo xtask call dev.settings_coverage.check --arg write_report false ;;
        command-parity)
            description="parity of the commands: the catalogue of the tooling follows its schema; each command in it, its help and its gate; the tools of MCP and the manual of UTCP follow the catalogue; every command of the catalogue is a subcommand of the terminal t3dd, on three compositions of modules, and the other way"
            shown="cargo xtask call dev.ignored_test.run, test commands::tests::parity_dev_commands_reach_every_surface_of_the_tool of xtask, then test parity_mcp_schemas of t3dd_mcp (--test surface), then tests terminal::tests::parity_terminal (--lib) and parity_terminal_to_catalog (--test terminal) of t3dd_cli, then test parity_utcp of t3dd_utcp (--test manual)"
            set -- command_parity ;;
        bridge-alloc)
            # The boundary crates that exist and the realizations on them; each chooses its
            # platform by `cfg`, and says "skipped" on a machine without a GPU at the floor, the
            # one skip that does not fail the step (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md).
            description="the boundary crates and the realizations on them allocate nothing on the path of an image, without debug assertions; and, one test at a time, off the load of the whole suite: their medians and bounds of time, and the memory the card holds for the process; then, with the debug assertions the brake of the boundary needs, the bounds of time of a stop of the watcher of Metal waiting by slices: three tests on a host of Apple's systems (the line host: of rustc -vV names apple), none elsewhere, where the library of the realization of Metal is empty; a line skipped: fails the step, but the one of a machine without an adapter at the floor; on a host of Apple without slangc, the test of the allocations of the drawing is left out, and said"
            shown="cargo test --profile bridge-alloc -p t3dd_metal_bridge -p t3dd_gpu_metal -- --ignored --test-threads=1 --show-output --skip ::by_hand:: --skip sealed_tests::, then cargo test --profile bridge-alloc -p t3dd_platform --test window_buttons -- --ignored --test-threads=1 --show-output; the first must say no line skipped: but the one of no adapter at the floor, the second \"2 passed\" on a host of Apple's systems where T3DD_WINDOW_LOOP_TESTS=1 asks its windows, else the step says that they did not run; then cargo test -p t3dd_gpu_metal --lib -- --ignored --test-threads=1 tests::stop_in_slices::, which must say \"3 passed\" on a host of Apple's systems and \"0 passed\" elsewhere"
            set -- bridge_alloc ;;
        sealed-draw)
            description="the sealed tests of drawing of each crate of the list sealed_crates, which read the package of the test shaders, under the validation of Metal (MTL_DEBUG_LAYER=1, set by the step): their count N listed for each crate, then their run one at a time, which must say N passed and no line skipped:; skipped, with its reason, where the seal compiled nothing (off Apple's systems, or without slangc)"
            shown="for each of $sealed_crates: cargo test -p <crate> --lib -- --ignored --list sealed_tests:: (N), then MTL_DEBUG_LAYER=1 cargo test -p <crate> --lib -- --ignored --test-threads=1 --show-output sealed_tests::, which must say \"N passed\" and no line skipped:"
            set -- sealed_draw ;;
        gpu-metal)
            description="the conformance suite and the tests on the card of the realization of Metal, and those of its boundary, under the validation of Metal (MTL_DEBUG_LAYER=1); skipped by each test on a machine without an adapter at the floor"
            set -- env MTL_DEBUG_LAYER=1 cargo test -p t3dd_gpu_metal -p t3dd_metal_bridge ;;
        release)
            description="the release profile compiles, the bench targets of the crates linked too, without the key of development of the test shaders"
            shown="env -u T3DD_GPU_SHADER_TRUST_KEY -u T3DD_TEST_SHADERS cargo build --workspace --release; then the same with --bench '*' when a crate has a bench target"
            set -- release ;;
        shipped-build)
            # The proof that the aids of the tests stay out of what is shipped, each program
            # analysed alone in the release profile, in a build directory of its own
            # (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md`).
            description="no shipped program holds a test or an aid of the tests, the test pattern excepted (tools/hors-livre.tsv): the graph Cargo resolves for each, then the files its own analysis in the release profile read"
            set -- env -u T3DD_GPU_SHADER_TRUST_KEY -u T3DD_TEST_SHADERS cargo xtask call dev.shipped_build.check ;;
        test-optimized)
            # The tests of every crate built in an optimised build with the debug assertions,
            # behind which the test aids sit (`[profile.test-optimized]` of Cargo.toml): the build
            # `cargo test --profile test-optimized` runs (`docs/regles/07-conventions-rust.md`).
            description="the tests of the workspace compile in the optimised profile with the debug assertions (test-optimized)"
            set -- cargo check --workspace --tests --profile test-optimized ;;
        build-time-tool)
            description="the build-time tool works end to end, one trial per measure (not a measure)"
            shown="cargo xtask call dev.build_time.measure, mode <$(printf '%s' "$build_time_measures" | tr ' ' '|')>, one trial, in \$T3DD_BUILD_TIME_TOOL_DIR"
            set -- without_script_wrapper build_time_tool ;;
        web-target)
            description="the crates marked web-target compiled and analysed for wasm32-unknown-unknown (target not installed by the tooling: the CI installs it)"
            shown="cargo xtask call dev.target.check (web); dev.ignored_test.run, test features::tests::web_target_refuses_what_fails_on_the_web of xtask"
            set -- web_target ;;
        mobile-targets)
            description="the libraries of the crates of the foundation compiled for an iOS and an Android target; the crates of the engine with code of Apple's phones and tablets (the Metal layer among them), with their tests, compiled and analysed for iOS, then again with the options behind which such code sits (targets not installed by the tooling: the CI installs them; the C compiler and archiver of the Android kit named by CC_aarch64_linux_android and AR_aarch64_linux_android, set by the CI, for the foundation only)"
            shown="cargo xtask call dev.target.check (socle); dev.ignored_test.run, test features::tests::phone_targets_refuse_an_unguarded_system_call of xtask; cargo xtask call dev.target.check (apple_mobile); dev.ignored_test.run, test features::tests::apple_mobile_target_refuses_an_unguarded_system_call of xtask; the four run, each whatever the others give, and those that failed are named"
            set -- mobile_targets ;;
        profiler-capture)
            description="a capture by tracy-capture started after the start of a run that records on demand receives zones (tracy-capture and tracy-csvexport on the PATH)"
            shown="cargo xtask call dev.ignored_test.run, test capture_after_start::a_capture_started_after_the_start_receives_zones of p0-profilage (--test run --features $capture_features)"
            set -- profiler_capture ;;
        frame-realtime)
            description="the tests of the conductor that bound a duration of real time, each alone (a machine at rest)"
            shown="the list of tests compared with the marks of the sources and with the names cargo test --package t3dd_frame --all-targets -- --ignored --list gives, then cargo xtask call dev.ignored_test.run of t3dd_frame (--test l2_conductor), for each of: $(printf '%s' "$frame_realtime_tests" | tr '\n' ' ')"
            set -- frame_realtime ;;
        bench)
            description="the projects of bench/, outside the workspace: format, lints of their manifests, lock, lints, tests, licences"
            shown="cargo xtask call dev.bench.check"
            set -- without_script_wrapper cargo xtask call dev.bench.check ;;
        build-settings)
            description="the tests of each crate that reads a numeric build setting, every one of its build settings at the least value it admits, then at the most"
            set -- cargo xtask call dev.build_settings.check ;;
        *)
            return 3 ;;
    esac
    case "$action" in
        describe) printf '%-20s %s\n%-20s %s\n' "$name" "$description" "" "${shown:-$*}" ;;
        run)
            if [ "$1" = cargo ] && [ "$2" = deny ]; then
                require_cargo_deny || return 1
            fi
            "$@" ;;
    esac
}

usage() {
    printf 'Usage: tools/check.sh [--help | --cargo-deny-install | --cargo-nextest-install |\n'
    printf '                       [--lot [--base <commit>]] <step>...]\n\n'
    printf 'Without a step, runs the default steps:\n\n'
    for step_name in $default_steps; do
        step "$step_name" describe
    done
    printf '\nWith --lot, the check of a lot, the steps are: %s.\n' "$lot_steps"
    printf 'The tests of the crates the change touches run; the crates that depend on them are\n'
    printf 'compiled and analysed only. The change is read since <commit>, by default since the\n'
    printf 'last commit shared with develop. The full check still runs before the push of develop.\n'
    printf '\nRun only when named:\n\n'
    for step_name in $on_demand_steps; do
        step "$step_name" describe
    done
}

# Whether the step `$1` runs: always in a full check; in the check of a lot, 1 when the change
# concerns nothing it checks, `skip_reason` saying why.
skip_reason=""
step_concerned() {
    local wanted crate
    skip_reason=""
    [ -n "$lot_scope" ] || return 0
    [ "$1" = conformity ] && return 0
    if [ "$lot_scope" = documents ]; then
        skip_reason="the change holds documents alone"
        return 1
    fi
    case "$1" in
        fmt|hardcoded) return 0 ;;
        settings-no-default) wanted="t3dd_settings t3dd_scene" ;;
        profiling-full) wanted="t3dd_profiling p0-profilage" ;;
        command-parity) wanted="xtask t3dd_mcp t3dd_cli t3dd_utcp" ;;
        math-api) wanted="t3dd_math" ;;
        bridge-alloc) wanted="t3dd_metal_bridge t3dd_gpu_metal" ;;
        sealed-draw) wanted="$sealed_crates" ;;
        *)
            if [ "$lot_scope" = none ]; then
                skip_reason="the change touches no crate"
                return 1
            fi
            # Without a feature to turn on, the step would do again what the plain one does.
            if [ "$1" = clippy-all-features ] && [ -z "$reached_features" ]; then
                skip_reason="no crate reached has a feature: clippy does the same"
                return 1
            fi
            if [ "$1" = test-all-features ] && [ -z "$touched_features" ]; then
                skip_reason="no crate touched has a feature: test does the same"
                return 1
            fi
            return 0 ;;
    esac
    for crate in $wanted; do
        case " $touched_crates " in
            *" $crate "*) return 0 ;;
        esac
    done
    skip_reason="the change touches none of: $wanted"
    return 1
}

# What the check of a lot reads, from `dev.changed_crates.list`: the scope (`crates`, `documents` or
# `none`; empty in a full check), the base, why the full check is needed before develop (empty when
# no common file changed), the crates touched, what holds the files that touch no crate, the crates
# touched with a library, those whose tests a feature changes, the crates reached (touched, or
# depending on one touched), and, for each of the two lists, the argument of its features permitted
# on this system.
lot_scope=""
lot_base=""
full_check_reason=""
touched_crates=""
outside_crates=""
touched_libraries=""
touched_with_features=""
touched_features=""
reached_crates=""
reached_features=""

# The reading of the change, as a line of the table of the durations.
read_change_name="(read the change)"

# Reads the change since the commit `$1`, empty for the default of the tooling. 1 when it cannot be
# read: the crates of the lot are not known, so none of its steps runs.
read_change() {
    local exports crate dependents=""
    local -a base_arguments=()
    [ -n "$1" ] && base_arguments=(--arg base "$1")
    exports="$(cargo xtask call dev.changed_crates.list \
        ${base_arguments[@]+"${base_arguments[@]}"} --result-text shell_exports)" || return 1
    eval "$exports"
    for crate in $reached_crates; do
        case " $touched_crates " in
            *" $crate "*) ;;
            *) dependents="$dependents $crate" ;;
        esac
    done
    printf 'check of a lot since %s\n' "$lot_base"
    printf 'crates touched, tested: %s\n' "${touched_crates:-none}"
    printf 'crates that depend on them, compiled and analysed only:%s\n' "${dependents:- none}"
    [ -z "$outside_crates" ] \
        || printf 'files changed that touch no crate, tested by no step here, in: %s\n' \
            "$outside_crates"
    say_full_check_reason
}

# Says that the change needs the full check before develop, and why, when it does.
say_full_check_reason() {
    [ -z "$full_check_reason" ] \
        || printf 'full check needed before develop: %s\n' "$full_check_reason"
}

# The table of the durations, a line for each step of the run: its name, its result, its seconds.
durations=""

# Adds to the table the line of `$1`, whose result is `$2` and which started at `$3` of `SECONDS`,
# the count of bash.
add_duration() {
    durations="$durations$(printf '%-22s %-8s %8s' "$1" "$2" "$((SECONDS - $3))")
"
}

# Prints the table of the durations, and how long the run took.
print_durations() {
    printf '\n%-22s %-8s %8s\n%s%-22s %-8s %8s\n\n' step result seconds "$durations" \
        total "" "$SECONDS"
}

# Reads the command line before running anything: a misspelt step fails at once.
requested=""
of_a_lot=false
base=""
while [ "$#" -gt 0 ]; do
    argument="$1"
    shift
    case "$argument" in
        -h|--help|help)
            usage
            exit 0 ;;
        --cargo-deny-install)
            cargo_deny_install_command
            exit 0 ;;
        --cargo-nextest-install)
            cargo_nextest_install_command
            exit 0 ;;
        --lot)
            of_a_lot=true
            continue ;;
        --base|--base=*)
            of_a_lot=true
            base="${argument#--base}"
            base="${base#=}"
            if [ "$argument" = --base ] && [ "$#" -gt 0 ]; then
                base="$1"
                shift
            fi
            if [ -z "$base" ]; then
                printf '%s\n' '--base takes a commit' >&2
                exit "$usage_status"
            fi
            continue ;;
    esac
    if ! step "$argument" describe >/dev/null; then
        printf 'unknown step `%s`. Steps: %s %s\n' "$argument" "$default_steps" \
            "$on_demand_steps" >&2
        exit "$usage_status"
    fi
    requested="$requested $argument"
done
if [ "$of_a_lot" = true ]; then
    for step_name in $requested; do
        case " $lot_steps " in
            *" $step_name "*) ;;
            *)
                printf 'the step `%s` is not of the check of a lot. Its steps: %s\n' "$step_name" \
                    "$lot_steps" >&2
                exit "$usage_status" ;;
        esac
    done
    started="$SECONDS"
    if ! read_change "$base"; then
        add_duration "$read_change_name" FAILED "$started"
        print_durations
        printf 'the change could not be read (dev.changed_crates.list failed above): no step ran\n' >&2
        exit 1
    fi
    add_duration "$read_change_name" passed "$started"
    [ -n "$requested" ] || requested="$lot_steps"
fi
[ -n "$requested" ] || requested="$default_steps"

failed=""
for step_name in $requested; do
    printf '\n== %s\n' "$step_name"
    left_out=""
    played_tests=""
    if ! step_concerned "$step_name"; then
        say_skipped "$step_name"
        continue
    fi
    if needs_seal "$step_name" && ! sealed_for_steps; then
        printf 'seal of the test shaders failed: %s\n' "$seal_failure" >&2
        printf '== %s: FAILED\n' "$step_name"
        failed="$failed $step_name"
        add_duration "$step_name" FAILED "$SECONDS"
        continue
    fi
    if ! sealed_package_there "$step_name"; then
        say_skipped "$step_name"
        continue
    fi
    started="$SECONDS"
    if step "$step_name" run; then
        result=passed
    else
        result=FAILED
        failed="$failed $step_name"
    fi
    printf '== %s: %s\n' "$step_name" "$result"
    add_duration "$step_name" "$result" "$started"
done

print_durations
if [ "$of_a_lot" = true ]; then
    left_to_the_full_check=""
    for step_name in $default_steps; do
        case " $lot_steps " in
            *" $step_name "*) ;;
            *) left_to_the_full_check="$left_to_the_full_check $step_name" ;;
        esac
    done
    printf 'steps left to the full check:%s\n' "$left_to_the_full_check"
fi
say_full_check_reason
if [ -n "$failed" ]; then
    printf 'Failed:%s\n' "$failed"
    exit 1
fi
printf 'All steps passed.\n'

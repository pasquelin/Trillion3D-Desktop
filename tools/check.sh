#!/usr/bin/env bash
# Every check of the workspace, in one place. What a lot passes before its merge is what
# the CI runs at each gate, with five differences:
#   - `advisories` runs only when named: it reads live data;
#   - `build-time-tool` runs only when named: it builds the workspace three times and
#     holds the machine;
#   - `bench` runs only when named, and only on the machine of the maintainer, never in
#     the CI: the loops of prep-maths read the maths library of Trillion3D, which only that
#     machine has;
#   - `web-target` and `mobile-targets` run only when named: they compile for targets the
#     tooling does not install; only the CI installs them (DEC-142, DEC-211).
#     `mobile-targets` also needs the C compiler and the archiver of the Android kit,
#     named by CC_aarch64_linux_android and AR_aarch64_linux_android, which the CI sets;
#     without them it says so, naming both, before it compiles anything;
#   - `profiler-capture` runs only when named, never in the CI: it needs the capture tools
#     of Tracy, which the tooling does not install;
#   - the CI also runs on Linux and Windows, which only it sees.
# The CI calls this script step by step; it does not restate the command lines.
#
# Usage:
#   tools/check.sh              run the default steps; report at the end the ones that
#                               failed
#   tools/check.sh <step>...    run only the named steps, in the order given, on-demand
#                               steps included
#   tools/check.sh --help       list the steps
#   tools/check.sh --cargo-deny-install
#                               print the command that installs the pinned cargo-deny
#
# A failed step does not stop the others. The exit status is 0 when every step run
# passed, 1 when one failed, 2 when the command line is not understood.
#
# Written for the bash of macOS (3.2), of Linux, and Git Bash on Windows.

set -u

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 2

# Warnings are refused by Cargo itself (`build.warnings`), for every compiler it drives
# on the workspace's own crates (rustc, clippy and rustdoc) and, since Cargo 1.100 (the
# lints are stable there; Cargo's changelog notes the support in `build.warnings` as
# nightly-only in 1.98), for Cargo's own lints. Unlike RUSTFLAGS, it keeps the
# `rustflags` of .cargo/config.toml and does not change what is compiled.
export CARGO_BUILD_WARNINGS=deny

# The steps a run without argument takes, in this order. They are what a lot passes
# before its merge: none of them depends on data that changes without a commit.
default_steps="fmt clippy clippy-all-features test test-all-features doc profiling-full conformity deny crate-graph release"

# Steps that run only when named: `advisories`, `build-time-tool`, `web-target` and
# `mobile-targets` each in a job of its own in the CI, `bench` never in the CI (see the
# head of this file). `advisories` reads live data, the advisory database and the
# registry, through the network: an advisory published on an unrelated dependency, or a
# tree without network, would block a lot. `build-time-tool` builds a copy of the
# workspace three times and holds the machine. `bench` checks the projects of bench/,
# outside the workspace (`cargo xtask bench-check`); the loops of prep-maths read the maths
# library of Trillion3D, present on the machine of the maintainer only. `web-target` and
# `mobile-targets` need targets that only the CI installs, and `mobile-targets` the C
# compiler of the Android kit (see the head of this file). `profiler-capture` needs the
# capture tools of Tracy on the PATH.
on_demand_steps="advisories build-time-tool bench web-target mobile-targets profiler-capture"

# The measures `build-time-tool` runs, one trial each. Their results are not measures.
build_time_measures="cold incremental no-change"

# The folder where `build-time-tool` builds (`build/`) and writes its results
# (`results/<measure>.not-a-measure.json`); by default in the system's temporary folder.
# The CI sets it under the runner's temporary folder, to keep what it holds.
system_temporary="${TMPDIR:-/tmp}"
build_time_folder="${T3DD_BUILD_TIME_TOOL_DIR:-${system_temporary%/}/t3dd-build-time-tool}"

# The file that pins the version of cargo-deny, written once there.
pinned_in=.github/workflows/ci.yml

# Prints the command that installs the cargo-deny version the CI pins. The value may be
# written bare or between single or double quotes. tools/check-conformite.sh asks for
# this line too (`--cargo-deny-install`): one reading of the version.
cargo_deny_install_command() {
    local version
    version="$(sed -n "s/^[[:space:]]*CARGO_DENY_VERSION:[[:space:]]*[\"']\{0,1\}\([0-9][0-9.]*\)[\"']\{0,1\}[[:space:]]*\(#.*\)\{0,1\}$/\1/p" \
        "$pinned_in" 2>/dev/null | head -1)"
    printf 'cargo install cargo-deny --version %s --locked\n' "${version:-<see $pinned_in>}"
}

# Fails, saying how to install it, when cargo-deny is missing.
require_cargo_deny() {
    if ! command -v cargo-deny >/dev/null 2>&1; then
        printf 'cargo-deny is missing. Install the pinned version: %s\n' \
            "$(cargo_deny_install_command)" >&2
        return 1
    fi
}

# Runs every measure of the build-time tool with one trial, all of them even when one
# fails, and fails at the end if one failed. A failed measure keeps its logs.
build_time_tool() {
    local measure failed=""
    for measure in $build_time_measures; do
        cargo xtask build-time "$measure" \
            --trials 1 \
            --build-dir "$build_time_folder/build" \
            --output "$build_time_folder/results/$measure.not-a-measure.json" \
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
# (DEC-117), as `cargo xtask features-list` reads them. One argument, or none when the
# workspace has no feature. The list is read once per run, by the first step that needs it.
permitted_features=""
permitted_features_read=false
with_permitted_features() {
    if [ "$permitted_features_read" = false ]; then
        permitted_features="$(cargo xtask features-list)" || return 1
        permitted_features_read=true
    fi
    # shellcheck disable=SC2086 # one word, or none
    "$@" $permitted_features
}

# The full recording of the profiler: with every feature on, `instrumentation-on-demand`
# is on too, and the `-all-features` steps only test the recording on demand
# (docs/design/workspace.md, §15.9). The feature of the example turns on the one of
# t3dd_profiling, and its own tests with it: the exchange with a profiler among them.
profiling_full() {
    cargo clippy --package t3dd_profiling --package p0-profilage --all-targets \
        --features p0-profilage/instrumentation \
        && cargo test --package t3dd_profiling --package p0-profilage \
            --features p0-profilage/instrumentation
}

# Runs the ignored test of the package `$1` whose whole path is `$2`, alone, with the
# arguments of Cargo that follow, and fails unless it ran: a test renamed would otherwise
# leave its step passing with nothing run. What the test
# prints goes to the terminal as it comes, and to a file of the temporary folder of the
# build directory, read once the test is over and removed, whatever the outcome. A
# subshell: `pipefail`, the variables and the removal hold for this function only (the
# variables are not `local`, which the removal, run as the subshell exits, would not see).
run_ignored_test() (
    set -o pipefail
    folder="${CARGO_TARGET_DIR:-$root/target}/tmp"
    mkdir -p "$folder" || exit 1
    log="$(mktemp "$folder/ignored-test.XXXXXX")" || exit 1
    trap 'rm -f "$log"' EXIT
    package="$1" test="$2"
    shift 2
    cargo test --package "$package" --locked "$@" -- --ignored --exact "$test" 2>&1 \
        | tee "$log" || exit 1
    if ! grep -q '^test result: ok\. 1 passed' "$log"; then
        printf 'the test %s did not run\n' "$test" >&2
        exit 1
    fi
)

# The crates the web target compiles, compiled and analysed for it; then the test that
# shows the analysis refuses a crate that reads the clock or a file.
web_target() {
    cargo xtask target-check web \
        && run_ignored_test xtask features::tests::web_target_refuses_what_fails_on_the_web
}

# The crates of the foundation compiled for the phone targets; then the test that shows the
# compilation refuses a call of one system left unguarded.
mobile_targets() {
    cargo xtask target-check socle \
        && run_ignored_test xtask features::tests::phone_targets_refuse_an_unguarded_system_call
}

# The features of the example under which a capture by Tracy's tool, started once the run
# is under way, is checked: the recording on demand (docs/design/workspace.md, §15.9).
capture_features="p0-profilage/instrumentation,t3dd_profiling/instrumentation-on-demand"

# A capture by tracy-capture, started after the example of P0 has started, in a build that
# records on demand: it receives zones, fewer than the run had.
profiler_capture() {
    run_ignored_test p0-profilage capture_after_start::a_capture_started_after_the_start_receives_zones \
        --test run --features "$capture_features"
}

# Describes the step `$1` when `$2` is `describe`; runs it when `$2` is `run`.
# Returns 3 for an unknown step.
step() {
    local name="$1" action="$2" description shown=""
    case "$name" in
        fmt)
            description="format of every crate"
            set -- cargo fmt --all --check ;;
        clippy)
            description="lints, default features"
            set -- cargo clippy --workspace --all-targets ;;
        clippy-all-features)
            description="lints, every feature permitted on this system on (the profiler client, in C++, among them)"
            shown="cargo clippy --workspace --all-targets \$(cargo xtask features-list)"
            set -- with_permitted_features cargo clippy --workspace --all-targets ;;
        test)
            description="tests, default features"
            set -- cargo test --workspace ;;
        test-all-features)
            # `xtask` has no feature: its suite would only run a second time.
            description="tests, every feature permitted on this system on, without xtask"
            shown="cargo test --workspace --exclude xtask \$(cargo xtask features-list)"
            set -- with_permitted_features cargo test --workspace --exclude xtask ;;
        doc)
            description="documentation of the workspace's crates, every feature permitted on this system on, warnings refused"
            shown="cargo doc --workspace --no-deps \$(cargo xtask features-list)"
            set -- with_permitted_features cargo doc --workspace --no-deps ;;
        profiling-full)
            description="lints and tests of the profiler recording from the start (instrumentation alone)"
            shown="cargo clippy --all-targets, then cargo test, --package t3dd_profiling --package p0-profilage --features p0-profilage/instrumentation"
            set -- profiling_full ;;
        conformity)
            description="rules of the project (licences and sources included)"
            set -- tools/check-conformite.sh ;;
        deny)
            description="licences, sources, bans of the dependencies (deny.toml)"
            set -- cargo deny check bans licenses sources ;;
        advisories)
            # Reads live data: it can fail without any commit. See the CI workflow.
            description="security advisories and yanked releases (live data)"
            set -- cargo deny check advisories ;;
        crate-graph)
            description="rules of the crate graph: layers, cycles, modules, platform features, dependencies, games, compiler"
            set -- cargo xtask crate-graph ;;
        release)
            description="the release profile compiles"
            set -- cargo build --workspace --release ;;
        build-time-tool)
            description="the build-time tool works end to end, one trial per measure (not a measure)"
            shown="cargo xtask build-time <$(printf '%s' "$build_time_measures" | tr ' ' '|')> --trials 1, in \$T3DD_BUILD_TIME_TOOL_DIR"
            set -- build_time_tool ;;
        web-target)
            description="the crates marked web-target compiled and analysed for wasm32-unknown-unknown (target installed by the CI)"
            shown="cargo xtask target-check web; cargo test --package xtask -- --ignored --exact features::tests::web_target_refuses_what_fails_on_the_web"
            set -- web_target ;;
        mobile-targets)
            description="the crates of the foundation compiled for an iOS and an Android target (targets installed by the CI; the C compiler and archiver of the Android kit named by CC_aarch64_linux_android and AR_aarch64_linux_android, set by the CI)"
            shown="cargo xtask target-check socle; cargo test --package xtask -- --ignored --exact features::tests::phone_targets_refuse_an_unguarded_system_call"
            set -- mobile_targets ;;
        profiler-capture)
            description="a capture by tracy-capture started after the start of a run that records on demand receives zones (tracy-capture and tracy-csvexport on the PATH)"
            shown="cargo test --package p0-profilage --test run --features $capture_features -- --ignored --exact capture_after_start::a_capture_started_after_the_start_receives_zones"
            set -- profiler_capture ;;
        bench)
            description="the projects of bench/, outside the workspace: format, lints of their manifests, lints, tests, licences"
            set -- cargo xtask bench-check ;;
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
    printf 'Usage: tools/check.sh [--help | --cargo-deny-install | <step>...]\n\n'
    printf 'Without a step, runs the default steps:\n\n'
    for step_name in $default_steps; do
        step "$step_name" describe
    done
    printf '\nRun only when named:\n\n'
    for step_name in $on_demand_steps; do
        step "$step_name" describe
    done
}

# Reads the command line before running anything: a misspelt step fails at once.
if [ "$#" -eq 0 ]; then
    requested="$default_steps"
else
    requested=""
    for argument in "$@"; do
        case "$argument" in
            -h|--help|help)
                usage
                exit 0 ;;
            --cargo-deny-install)
                cargo_deny_install_command
                exit 0 ;;
        esac
        if ! step "$argument" describe >/dev/null; then
            printf 'unknown step `%s`. Steps: %s %s\n' "$argument" "$default_steps" \
                "$on_demand_steps" >&2
            exit 2
        fi
        requested="$requested $argument"
    done
fi

failed=""
for step_name in $requested; do
    printf '\n== %s\n' "$step_name"
    if step "$step_name" run; then
        printf '== %s: passed\n' "$step_name"
    else
        printf '== %s: FAILED\n' "$step_name"
        failed="$failed $step_name"
    fi
done

printf '\n'
if [ -n "$failed" ]; then
    printf 'Failed:%s\n' "$failed"
    exit 1
fi
printf 'All steps passed.\n'

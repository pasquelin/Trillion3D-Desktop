#!/usr/bin/env bash
# Every check of the workspace, in one place: what a lot passes before its merge is
# what the CI runs at each gate. The CI calls this script step by step; it does not
# restate the command lines.
#
# Usage:
#   tools/check.sh              run every step; report at the end the ones that failed
#   tools/check.sh <step>...    run only the named steps, in the order given
#   tools/check.sh --help       list the steps
#
# A failed step does not stop the others. The exit status is 0 when every step run
# passed, 1 when one failed, 2 when the command line is not understood.
#
# Written for the bash of macOS (3.2), of Linux, and Git Bash on Windows.

set -u

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 2

# Warnings are refused by Cargo itself (`build.warnings`), for every compiler it drives
# on the workspace's own crates: rustc, clippy and rustdoc. Unlike RUSTFLAGS, it keeps
# the `rustflags` of .cargo/config.toml and does not change what is compiled.
export CARGO_BUILD_WARNINGS=deny

# The steps, in the order a full run takes them.
all_steps="fmt clippy clippy-all-features test test-all-features doc conformity deny advisories crate-graph release"

# Features: a feature is additive and compiles on the three systems. What belongs to one
# platform goes through `cfg`, not through a feature. So the workspace builds with every
# feature on, everywhere, and the `-all-features` steps hold for every system.
#
# Describes the step `$1` when `$2` is `describe`; runs it when `$2` is `run`.
# Returns 3 for an unknown step.
step() {
    local name="$1" action="$2" description
    case "$name" in
        fmt)
            description="format of every crate"
            set -- cargo fmt --all --check ;;
        clippy)
            description="lints, default features"
            set -- cargo clippy --workspace --all-targets ;;
        clippy-all-features)
            description="lints, every feature on (the profiler client, in C++, among them)"
            set -- cargo clippy --workspace --all-targets --all-features ;;
        test)
            description="tests, default features"
            set -- cargo test --workspace ;;
        test-all-features)
            # `xtask` has no feature: its suite would only run a second time.
            description="tests, every feature on, without xtask"
            set -- cargo test --workspace --all-features --exclude xtask ;;
        doc)
            description="documentation of the workspace's crates, warnings refused"
            set -- cargo doc --workspace --no-deps ;;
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
            description="layers and cycles of the crate graph"
            set -- cargo xtask crate-graph ;;
        release)
            description="the release profile compiles"
            set -- cargo build --workspace --release ;;
        *)
            return 3 ;;
    esac
    case "$action" in
        describe) printf '%-20s %s\n%-20s %s\n' "$name" "$description" "" "$*" ;;
        run) "$@" ;;
    esac
}

usage() {
    printf 'Usage: tools/check.sh [--help] [<step>...]\n\n'
    printf 'Without a step, runs them all. Steps:\n\n'
    for step_name in $all_steps; do
        step "$step_name" describe
    done
}

# Reads the command line before running anything: a misspelt step fails at once.
if [ "$#" -eq 0 ]; then
    requested="$all_steps"
else
    requested=""
    for argument in "$@"; do
        case "$argument" in
            -h|--help|help)
                usage
                exit 0 ;;
        esac
        if ! step "$argument" describe >/dev/null; then
            printf 'unknown step `%s`. Steps: %s\n' "$argument" "$all_steps" >&2
            exit 2
        fi
        requested="$requested $argument"
    done
fi

failed=""
count=0
for step_name in $requested; do
    count=$((count + 1))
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
printf 'All %d step(s) passed.\n' "$count"

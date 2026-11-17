#!/usr/bin/env bash
# Every check of the workspace, in one place: what a lot passes before its merge is
# what the CI runs at each gate, except `advisories`, which reads live data and runs
# only when named. The CI calls this script step by step; it does not restate the
# command lines.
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
# on the workspace's own crates: rustc, clippy and rustdoc. Unlike RUSTFLAGS, it keeps
# the `rustflags` of .cargo/config.toml and does not change what is compiled.
export CARGO_BUILD_WARNINGS=deny

# The steps a run without argument takes, in this order. They are what a lot passes
# before its merge: none of them depends on data that changes without a commit.
default_steps="fmt clippy clippy-all-features test test-all-features doc conformity deny crate-graph release"

# Steps that run only when named. `advisories` reads live data, the advisory database
# and the registry, through the network: an advisory published on an unrelated
# dependency, or a tree without network, would block a lot. The CI runs it in a job of
# its own.
on_demand_steps="advisories"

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
            description="documentation of the workspace's crates, every feature on, warnings refused"
            set -- cargo doc --workspace --no-deps --all-features ;;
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
        run)
            if [ "$1" = cargo ] && [ "$2" = deny ] && ! command -v cargo-deny >/dev/null 2>&1; then
                printf 'cargo-deny is missing. Install the pinned version: %s\n' \
                    "$(cargo_deny_install_command)" >&2
                return 1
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
    printf '\nRun only when named (live data, network):\n\n'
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

#!/usr/bin/env bash
# The command of the build-time bench: one series of `cargo xtask build-time`, run alone
# on the machine, with the conditions it ran in kept beside its result.
#
# Usage:
#   bench/temps-de-build/measure.sh <results folder> <name> <cold|incremental|no-change>
#                                   [build-time options] [-- <cargo build arguments>]
#
# Writes, in <results folder>, which must be outside the workspace:
#   <name>.json             the result of the measure (`--output` of the tool);
#   <name>.conditions.txt   the machine before and after: power, energy mode, thermal
#                           notes, the processes that use the processor most;
#   <name>.log              what the tool printed.
# The home directory is written `<home>` and the user's name `<user>` in the conditions
# and in what this script prints; the tool hides the home directory in its result.
#
# Refuses to start (exit status 3) when a compiler or Cargo is running, when the working
# tree has changes (a measure is taken on a commit), or when the results folder is inside
# the workspace (a result written there would be a change of the tree for the next
# measure, and would be copied with the workspace). Exit status 2 for a command line that
# is not understood or a results folder that cannot be created; otherwise the exit status
# of the measure.
#
# Environment variables that select a toolchain or an SDK (`RUSTUP_TOOLCHAIN`, `SDKROOT`)
# pass through to the measure, which records them.
#
# Written for the bash of macOS (3.2).

set -u

# Busiest process allowed when the series starts, in percent of one core as `ps` reports
# it: one and a half cores. Above it, another program takes cores the parallel part of a
# build uses; below it, the background of the reference machine (indexing, the terminal,
# the window server) is let through, or no series would ever start.
readonly QUIET_THRESHOLD_PERCENT=150

# Longest wait for the machine to calm down, in seconds. Past it the series starts all the
# same, and its conditions say how busy the machine was: a night of measures is not held
# up by one program that never stops.
readonly QUIET_WAIT_LIMIT_SECONDS=600

# Pause between two looks at the machine while waiting, in seconds.
readonly QUIET_POLL_SECONDS=10

# Number of processes written in the conditions, the busiest first.
readonly LISTED_PROCESSES=7
# Lines of `ps` that hold them, under its header line.
readonly LISTED_LINES=$((LISTED_PROCESSES + 1))

# The header of this file, from its second line up to the note on the bash it is written for.
usage() {
  sed -n '/^# Written for/q;2,$s/^# \{0,1\}//p' "$0"
}

if [ $# -lt 3 ]; then
  usage >&2
  exit 2
fi
case "$3" in
  cold|incremental|no-change) ;;
  *) usage >&2; exit 2 ;;
esac

root="$(cd "$(dirname "$0")/../.." && pwd)"
results_folder="$1"
name="$2"
measure="$3"
shift 3

# Writes its input with the home directory and the user's name hidden.
hide_user() {
  if [ -n "${HOME:-}" ] && [ -n "${USER:-}" ]; then
    sed -e "s#${HOME}#<home>#g" -e "s#${USER}#<user>#g"
  elif [ -n "${HOME:-}" ]; then
    sed -e "s#${HOME}#<home>#g"
  else
    cat
  fi
}

# The results folder is checked before it is created: a refused folder inside the
# workspace is not left behind as a change of the tree.
case "$results_folder" in
  /*) ;;
  *) results_folder="$(pwd)/$results_folder" ;;
esac
case "$results_folder/" in
  "$root"/*)
    echo "measure.sh: the results folder must be outside the workspace: $results_folder" \
      | hide_user >&2
    exit 3
    ;;
esac
mkdir -p "$results_folder" || exit 2
results_folder="$(cd "$results_folder" && pwd)"

if pgrep -x 'rustc|cargo' >/dev/null; then
  echo "measure.sh: a compiler or Cargo is running; a measure runs alone" >&2
  exit 3
fi
if [ -n "$(git -C "$root" status --porcelain)" ]; then
  echo "measure.sh: the working tree has changes; a measure is taken on a commit" >&2
  git -C "$root" status --short | hide_user >&2
  exit 3
fi

# The share of one core used by the busiest process, as a whole number.
busiest_percent() {
  ps -Ao %cpu -r | sed -n 2p | tr -d ' ' | cut -d. -f1
}

waited=0
while busiest="$(busiest_percent)"
  [ "${busiest:-0}" -ge "$QUIET_THRESHOLD_PERCENT" ] \
  && [ "$waited" -lt "$QUIET_WAIT_LIMIT_SECONDS" ]; do
  sleep "$QUIET_POLL_SECONDS"
  waited=$((waited + QUIET_POLL_SECONDS))
done

conditions="$results_folder/$name.conditions.txt"
log="$results_folder/$name.log"

snapshot() {
  echo "-- pmset -g therm ($1)"
  pmset -g therm
  echo "-- ps -Ao %cpu,comm -r | head -$LISTED_LINES ($1)"
  ps -Ao %cpu,comm -r | head -"$LISTED_LINES"
}

{
  echo "waited for a quieter machine: $waited s (busiest process then at ${busiest:-?} %, threshold $QUIET_THRESHOLD_PERCENT %)"
  echo "date_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "commit: $(git -C "$root" rev-parse HEAD)"
  echo "env: RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-} SDKROOT=${SDKROOT:-} CI=${CI:-}"
  echo "command: bench/temps-de-build/measure.sh <results folder> $name $measure $*"
  echo "-- pmset -g batt"
  pmset -g batt
  echo "-- pmset -g | grep powermode"
  pmset -g | grep -i powermode
  snapshot before
} 2>&1 | hide_user > "$conditions"

start=$(date +%s)
(cd "$root" && cargo xtask build-time "$measure" --output "$results_folder/$name.json" "$@") \
  > "$log" 2>&1
status=$?
end=$(date +%s)

{
  echo "-- exit status: $status, wall time of the whole measure: $((end - start)) s"
  snapshot after
} 2>&1 | hide_user >> "$conditions"

grep -E "trial|warning|error|stopped" "$log" | hide_user
exit $status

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
#   <name>.conditions.txt   the settings of this script, the machine before and after:
#                           power, energy mode, thermal notes, total load, the processes
#                           that use the processor most;
#   <name>.log              what the tool printed.
# The home directory is written `<home>`, the user's name `<user>` and the results folder
# `<results folder>` in the conditions, in the log and in the lines of the log it prints;
# the tool hides the home directory in its result. The messages of a refusal, on the
# error stream, hide the home directory and the user's name only, not the results folder.
#
# Before the series, it waits for the machine to calm down: the total load of the other
# programs (the sum of their `%cpu`, as `ps` reports it on macOS: a share of one core,
# a decaying average over up to a minute, so behind the machine) must fall under a
# limit. Past a longest wait, the series starts all the same, and its conditions say
# that the machine was not quiet, and by how much.
#
# One series at a time on the machine: the script holds a lock for all its run, a
# folder in /tmp holding its process number, removed when it ends, interrupted or not.
# Refuses to start (exit status 3) when the lock is held, when a compiler, Cargo or the
# build-time tool is running, when the working tree has changes (a measure is taken on a
# commit), when the results folder is inside the workspace (a result written there would
# be a change of the tree for the next measure, and would be copied with the workspace),
# or when a file of the series already exists. The compiler and the tree are checked
# again after the wait. A refused run leaves no file and no folder behind. Exit status 2
# for a command line or a setting that is not understood, or a results folder that cannot
# be created, or for a home directory, a user's name or a results folder that holds a
# line break; 4 when the load of the machine cannot be read before the series; 5 when
# hiding the paths fails, which leaves a file of the series incomplete; otherwise the
# exit status of the measure. The loads written in the conditions before and after the
# series are read in a subshell: one that cannot be read leaves its message in the
# conditions, and does not stop the measure.
#
# Settings, each an environment variable, a whole number read in base 10; unset, it
# takes its default; set but empty, it is refused:
#   T3DD_BENCH_LOAD_LIMIT_PERCENT   total load of the other programs under which the
#                                   series starts, in percent of one core [default: 400]
#   T3DD_BENCH_WAIT_LIMIT_SECONDS   longest wait for that [default: 600]
#   T3DD_BENCH_POLL_SECONDS         pause between two looks at the load [default: 10]
# The values in effect are written in the conditions.
#
# Environment variables that select a toolchain or an SDK (`RUSTUP_TOOLCHAIN`, `SDKROOT`)
# pass through to the measure, which records them.
#
# Written for the bash of macOS (3.2).

set -u

# Default total load of the other programs under which a series starts: four cores. The
# reference machine has 12 cores, 4 of them efficiency cores; past four cores of other
# work, it necessarily takes performance cores a build would use. Lower, the background
# of the machine (the virtual machine of a container tool, indexing, the terminal, the
# window server) would keep most series waiting to the end.
readonly DEFAULT_LOAD_LIMIT_PERCENT=400

# Default longest wait for the machine to calm down: ten minutes. A night of measures is
# not held up by one program that never stops; the conditions say how busy it was.
readonly DEFAULT_WAIT_LIMIT_SECONDS=600

# Default pause between two looks at the load, while waiting.
readonly DEFAULT_POLL_SECONDS=10

# The lock of the bench: one folder for the whole machine, in the temporary folder shared
# by every user (the one of `TMPDIR` is a user's own). Created at once or not at all.
readonly LOCK_FOLDER=/tmp/t3dd-build-time-bench.lock

# Processes that make a measure refuse to start: a compiler, Cargo, or the build-time
# tool itself, which replaces `cargo xtask` and runs while no Cargo does.
readonly BUSY_PROCESSES='rustc|cargo|xtask'

# Number of processes written in the conditions, the busiest first. It changes what is
# written, not what is measured.
readonly LISTED_PROCESSES=7
# Lines of `ps` that hold them, under its header line.
readonly LISTED_LINES=$((LISTED_PROCESSES + 1))

# The header of this file, from its second line up to the note on the bash it is written for.
usage() {
  sed -n '/^# Written for/q;2,$s/^# \{0,1\}//p' "$0"
}

# A setting: the variable `$1` when it is set, else the default `$2`. A value set but
# empty, or that is not a whole number, is refused; leading zeros are read in base 10.
setting() {
  local value
  eval "value=\${$1-$2}"
  case "$value" in
    ''|*[!0-9]*)
      echo "measure.sh: $1 must be a whole number, not '$value'" >&2
      exit 2
      ;;
  esac
  echo $((10#$value))
}

if [ $# -lt 3 ]; then
  usage >&2
  exit 2
fi
case "$3" in
  cold|incremental|no-change) ;;
  *) usage >&2; exit 2 ;;
esac

load_limit="$(setting T3DD_BENCH_LOAD_LIMIT_PERCENT "$DEFAULT_LOAD_LIMIT_PERCENT")" || exit 2
wait_limit="$(setting T3DD_BENCH_WAIT_LIMIT_SECONDS "$DEFAULT_WAIT_LIMIT_SECONDS")" || exit 2
poll="$(setting T3DD_BENCH_POLL_SECONDS "$DEFAULT_POLL_SECONDS")" || exit 2
if [ "$poll" -eq 0 ]; then
  echo "measure.sh: T3DD_BENCH_POLL_SECONDS must be at least 1" >&2
  exit 2
fi

# Takes the lock of the bench, or refuses: another series runs, or waits to run.
if ! mkdir "$LOCK_FOLDER" 2>/dev/null; then
  holder="$(cat "$LOCK_FOLDER/pid" 2>/dev/null)"
  if [ -n "$holder" ] && ps -p "$holder" >/dev/null 2>&1; then
    echo "measure.sh: another series holds the lock of the bench ($LOCK_FOLDER), process $holder" >&2
  else
    echo "measure.sh: the lock of the bench ($LOCK_FOLDER) was left by an interrupted run" \
      "(process ${holder:-unknown}, no longer running); once sure no measure.sh runs," \
      "remove it with: rm -r $LOCK_FOLDER" >&2
  fi
  exit 3
fi
# Removed when the script ends, whatever ends it but a kill that cannot be caught.
trap 'rm -rf "$LOCK_FOLDER"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
echo "$$" > "$LOCK_FOLDER/pid"

root="$(cd -P "$(dirname "$0")/../.." && pwd -P)" || exit 2
results_given="$1"
name="$2"
measure="$3"
shift 3

case "$name" in
  ''|*/*)
    echo "measure.sh: the name of the series must be a file name, without '/'" >&2
    exit 2
    ;;
esac

# The results folder, its links resolved, whether it exists yet or not: the deepest folder
# of its path that exists is resolved, and the part that does not exist yet is added back.
results_folder_of() {
  local folder="$1" missing="" base
  case "$folder" in
    /*) ;;
    *) folder="$(pwd -P)/$folder" ;;
  esac
  while [ ! -d "$folder" ]; do
    base="$(basename "$folder")"
    case "$base" in
      .|..)
        echo "measure.sh: the part of the results folder that does not exist yet may not hold '.' or '..'" >&2
        return 1
        ;;
    esac
    missing="/$base$missing"
    folder="$(dirname "$folder")"
  done
  echo "$(cd -P "$folder" && pwd -P)$missing"
}
results_folder="$(results_folder_of "$results_given")" || exit 2

# The three values hidden below are matched line by line: a line break in one of them
# cannot be hidden, and is refused.
case "${HOME:-}${USER:-}${results_folder}" in
  *'
'*)
    echo "measure.sh: the home directory, the user's name and the results folder may not hold a line break" >&2
    exit 2
    ;;
esac

# Writes `$1` with a backslash before each character a basic regular expression of sed
# reads as special, and before `#`, the separator of the scripts below: the value is then
# matched as it is written. The replacements are fixed words, with no `&` or `\`. sed runs
# in the C locale, here and below: the values and the text are matched as bytes, and a
# byte that is not UTF-8 does not stop it.
sed_literal() {
  printf '%s\n' "$1" | LC_ALL=C sed 's/[[\\.*^$#]/\\&/g'
}

# The sed scripts of the two functions below, built once: the values they hide do not
# change during the run.
home_script=""
if [ -n "${HOME:-}" ]; then
  home_script="s#$(sed_literal "$HOME")#<home>#g;"
fi
if [ -n "${USER:-}" ]; then
  home_script="${home_script}s#$(sed_literal "$USER")#<user>#g;"
fi
user_script="s#$(sed_literal "$results_folder")#<results folder>#g;${home_script}"

# Writes its input with the home directory and the user's name hidden.
hide_home() {
  LC_ALL=C sed -e "${home_script}s#^##"
}

# Writes its input with the results folder hidden too: what goes into the files of the
# series, which are read without that folder. One sed for the three.
hide_user() {
  LC_ALL=C sed -e "${user_script}s#^##"
}

# A masking that fails would leave the files of the series empty or cut: it stops the
# series. Tried once here, before anything is measured.
if ! hide_user < /dev/null > /dev/null; then
  echo "measure.sh: the paths to hide cannot be written as a sed script; nothing measured" >&2
  exit 5
fi

case "$results_folder/" in
  "$root"/*)
    echo "measure.sh: the results folder must be outside the workspace: $results_folder" \
      | hide_home >&2
    exit 3
    ;;
esac

conditions="$results_folder/$name.conditions.txt"
log="$results_folder/$name.log"
result="$results_folder/$name.json"
for file in "$result" "$conditions" "$log"; do
  if [ -e "$file" ]; then
    echo "measure.sh: the series exists already: $file" | hide_home >&2
    exit 3
  fi
done

# Refuses a measure that would not run alone, or not on a commit.
refuse_unless_alone() {
  if pgrep -x "$BUSY_PROCESSES" >/dev/null; then
    echo "measure.sh: a compiler, Cargo or the build-time tool is running; a measure runs alone" >&2
    exit 3
  fi
  if [ -n "$(git -C "$root" status --porcelain)" ]; then
    echo "measure.sh: the working tree has changes; a measure is taken on a commit" >&2
    git -C "$root" status --short | hide_home >&2
    exit 3
  fi
}

# The total load of the other programs, in percent of one core, as a whole number: the
# sum of the `%cpu` of every process but this script. `ps` is read in the C locale, whose
# decimal mark is a point whatever the language of the system.
total_load() {
  LC_ALL=C ps -Ao pid=,%cpu= | awk -v self="$$" '$1 != self { sum += $2 } END { printf "%d\n", sum }'
}

# Reads the total load, or stops: a load that cannot be read would let the wait pass.
read_load() {
  local load
  load="$(total_load)"
  case "$load" in
    ''|*[!0-9]*)
      echo "measure.sh: cannot read the load of the machine (read '$load')" >&2
      exit 4
      ;;
  esac
  echo "$load"
}

refuse_unless_alone

waited=0
load="$(read_load)" || exit 4
while [ "$load" -ge "$load_limit" ] && [ "$waited" -lt "$wait_limit" ]; do
  sleep "$poll"
  waited=$((waited + poll))
  load="$(read_load)" || exit 4
done

# Checked again: a compiler started, or the tree changed, during the wait.
refuse_unless_alone

mkdir -p "$results_folder" || exit 2

# Stops the series (exit status 5) when hiding the paths in a file of the series failed:
# `$1` is the exit status of the masking, `$2` what the file is, `$3` its path, `$4` what
# follows for the series. The file is named under `<results folder>`, as elsewhere. With
# `$5` set to `remove`, the file is removed: nothing was measured, and the series can be
# run again under the same name.
stop_unless_hidden() {
  [ "$1" -eq 0 ] && return 0
  local shown="<results folder>/${3##*/}"
  if [ "${5:-}" = remove ]; then
    rm -f "$3"
    echo "measure.sh: hiding the paths in the $2 failed: $shown is removed$4" >&2
  else
    echo "measure.sh: hiding the paths in the $2 failed: $shown is incomplete$4" >&2
  fi
  exit 5
}

snapshot() {
  echo "-- total load of the other programs ($1): $(read_load) %"
  echo "-- pmset -g therm ($1)"
  pmset -g therm
  echo "-- LC_ALL=C ps -Ao %cpu,comm -r | head -$LISTED_LINES ($1)"
  LC_ALL=C ps -Ao %cpu,comm -r | head -"$LISTED_LINES"
}

{
  echo "settings: T3DD_BENCH_LOAD_LIMIT_PERCENT=$load_limit T3DD_BENCH_WAIT_LIMIT_SECONDS=$wait_limit T3DD_BENCH_POLL_SECONDS=$poll"
  if [ "$load" -ge "$load_limit" ]; then
    echo "the machine was NOT quiet: after the longest wait, $waited s, the total load was $load %, $((load - load_limit)) points above the limit of $load_limit %"
  else
    echo "waited for a quieter machine: $waited s (total load then at $load %, limit $load_limit %)"
  fi
  echo "date_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "commit: $(git -C "$root" rev-parse HEAD)"
  echo "env: RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-} SDKROOT=${SDKROOT:-} CI=${CI:-}"
  # Each word quoted for the shell, so that the line can be run again as it is written;
  # only the results folder is to be given.
  printf 'command: bench/temps-de-build/measure.sh <results folder> '
  printf '%q ' "$name" "$measure" "$@"
  echo
  echo "-- pmset -g batt"
  pmset -g batt
  echo "-- pmset -g | grep -i powermode"
  pmset -g | grep -i powermode
  snapshot before
} 2>&1 | hide_user > "$conditions"
stop_unless_hidden "${PIPESTATUS[1]}" conditions "$conditions" "; nothing measured" remove

start=$(date +%s)
(cd "$root" && exec cargo xtask build-time "$measure" --output "$result" "$@") 2>&1 \
  | hide_user > "$log"
statuses=("${PIPESTATUS[@]}")
status=${statuses[0]}
end=$(date +%s)
stop_unless_hidden "${statuses[1]}" log "$log" ", the series is not to be published"

{
  echo "-- exit status: $status, wall time of the whole measure: $((end - start)) s"
  snapshot after
} 2>&1 | hide_user >> "$conditions"
stop_unless_hidden "${PIPESTATUS[1]}" conditions "$conditions" ", the series is not to be published"

grep -E "trial|warning|error|stopped" "$log"
exit "$status"

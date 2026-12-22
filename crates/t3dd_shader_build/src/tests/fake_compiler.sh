#!/bin/sh
# The compiler and the validation of the tests of the build: it writes a module of SPIR-V and a
# reflection it finds in the folder it runs in, and fails or never ends when its entry point says so.
# It is kept in the repository, and never written by a test: a program just written may still be open
# for writing by another thread's launch when it runs.
case "$1" in
-v | --version)
    echo "2026.24"
    exit 0
    ;;
esac
out=
reflection=
entry=
value=0
said="$*"
while [ $# -gt 0 ]; do
    case "$1" in
    -o)
        out=$2
        shift
        ;;
    -reflection-json)
        reflection=$2
        shift
        ;;
    -entry)
        entry=$2
        shift
        ;;
    -DT3DD_AXIS_*) value=${1##*=} ;;
    esac
    shift
done
# The validation is given a module, and writes nothing.
[ -n "$out" ] || exit 0
echo "$said" >>launches.log
case "$entry" in
crash)
    # As slangc 2026.24 says it.
    printf 'error[E30015]: undefined identifier\n --> crash.slang:3:20\n' >&2
    kill -KILL $$
    ;;
hang)
    sleep 600 &
    echo "$$ $!" >>processes.log
    wait
    ;;
esac
cp "module-$value.spv" "$out" && cp reflection.json "$reflection"

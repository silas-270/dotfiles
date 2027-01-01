#!/usr/bin/env bash
# keep-alive.sh <program> [args...] - restarts a program when it crashes.
#
# A normal exit or a kill (theme switcher, logout) ends this script as well.
# Five crashes in a row within seconds mean something is really broken: give up.

fails=0
while :; do
    start=$SECONDS
    "$@"
    rc=$?
    case $rc in
        0|126|127|130|137|143) exit "$rc" ;;
    esac
    (( SECONDS - start < 10 )) && (( ++fails )) || fails=1
    if (( fails >= 5 )); then
        echo "[keep-alive] $1 keeps crashing (exit $rc), giving up." >&2
        exit "$rc"
    fi
    sleep 1
done

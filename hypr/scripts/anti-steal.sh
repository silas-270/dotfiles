#!/bin/bash
# anti-steal: Signal message to my own phone when the charger is pulled while
# the screen is locked. Armed with SUPER+A on the lockscreen, disarmed only by
# unlocking (a second SUPER+A does nothing, or a thief could switch it off).
#
#   anti-steal.sh arm     start watching (only while hyprlock is running)
#   anti-steal.sh label   status text for hyprlock
#   anti-steal.sh watch   the watcher itself, started by arm
set -uo pipefail

# Overridable for tests
AC="${ANTI_STEAL_AC:-/sys/class/power_supply/AC/online}"
SIGNAL="${ANTI_STEAL_SIGNAL:-$HOME/.local/bin/signal-cli}"
LOCKER="${ANTI_STEAL_LOCKER:-hyprlock}"
STATE="${ANTI_STEAL_STATE:-$XDG_RUNTIME_DIR/anti-steal}"
ACCOUNTS="$HOME/.local/share/signal-cli/data/accounts.json"

locked() { pgrep -u "$UID" -x "$LOCKER" >/dev/null; }
plugged() { [[ "$(cat "$AC" 2>/dev/null)" == 1 ]]; }
state() { echo "$1" >"$STATE"; }

# listAccounts asks the server, so this also notices an unlinked device
signal_ok() { timeout 30 "$SIGNAL" listAccounts 2>/dev/null | grep -q '^Number:'; }

# --notify-self: a plain note-to-self would not make the phone ring
send() {
    local number
    number=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["accounts"][0]["number"])' "$ACCOUNTS") || return 1
    timeout 30 "$SIGNAL" -a "$number" send --notify-self -m "$1" "$number" >/dev/null
}

alert() {
    local text try
    text="🚨 Ladekabel vom Laptop gezogen! ($(date +%H:%M:%S))"
    state sending
    for try in {1..20}; do
        locked || return
        if send "$text"; then
            state sent
            return
        fi
        sleep 3
    done
    state failed
}

watch() {
    trap 'rm -f "$STATE"' EXIT
    trap 'exit 0' TERM INT
    if plugged; then state checking; else state unplugged; fi
    local ready=armed was_plugged=0
    plugged && was_plugged=1
    # In the background, so that pulling the charger is noticed right away
    rm -f "$STATE.nosignal"
    { signal_ok || touch "$STATE.nosignal"; } &
    local check=$!
    while locked; do
        if [[ -n "$check" ]] && ! kill -0 "$check" 2>/dev/null; then
            check=""
            [[ -e "$STATE.nosignal" ]] && ready=nosignal
            rm -f "$STATE.nosignal"
            ((was_plugged)) && state "$ready"
        fi
        if plugged; then
            ((was_plugged)) || state "$ready"
            was_plugged=1
        elif ((was_plugged)); then
            was_plugged=0
            alert
        fi
        sleep 0.3
    done
}

case "${1:-}" in
arm)
    locked || exit 0
    # The inhibitor keeps the laptop awake when the lid is closed and ignores a
    # short press of the power button. The fixed unit name prevents duplicates.
    systemd-run --user --quiet --collect --unit=anti-steal \
        systemd-inhibit --what=handle-lid-switch:handle-power-key:sleep --mode=block \
        --who=anti-steal --why="Diebstahlschutz ist scharf" \
        "$(realpath "$0")" watch 2>/dev/null
    ;;
watch) watch ;;
label)
    case "$(cat "$STATE" 2>/dev/null)" in
    "") echo "[ SUPER+A: arm theft alert ]" ;;
    checking) echo "[ ARMED, checking Signal ... ]" ;;
    armed) echo "[ ARMED ]" ;;
    nosignal) echo "[ SIGNAL NOT WORKING ]" ;;
    unplugged) echo "[ plug in the charger to arm ]" ;;
    sending) echo "[ CHARGER PULLED, sending ... ]" ;;
    sent) echo "[ CHARGER PULLED, owner notified ]" ;;
    failed) echo "[ CHARGER PULLED, message failed ]" ;;
    esac
    ;;
*)
    echo "usage: anti-steal.sh arm|label|watch" >&2
    exit 2
    ;;
esac

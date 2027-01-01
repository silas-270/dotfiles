#!/usr/bin/env bash
# Der Elefant warnt, wenn der Akku unter SCHWELLE Prozent faellt. Startet mit Hyprland
# (hyprland.lua) und prueft sofort, also auch direkt nach dem Hochfahren. Laeuft immer,
# unabhaengig von der Session (SUPER+E). Einmal pro Entladung, nach dem Laden wieder scharf.

SCHWELLE=7     # Prozent, gewarnt wird darunter
INTERVALL=20   # Sekunden

export NO_AT_BRIDGE=1
RUN=${XDG_RUNTIME_DIR:-/tmp}
LOCK=$RUN/elefant.lock             # derselbe wie in elefant-session.sh
OVERLAY=${ELEFANT_OVERLAY:-~/.config/hypr/scripts/elefant-overlay.py}
BAT=${ELEFANT_BAT:-/sys/class/power_supply/BAT0}

exec 9>"$RUN/elefant-akku.lock"    # nur ein Waechter gleichzeitig
flock -n 9 || exit 0

gewarnt=0
while :; do
    prozent=$(cat "$BAT/capacity" 2>/dev/null)
    status=$(cat "$BAT/status" 2>/dev/null)
    if [[ $status != Discharging ]]; then
        gewarnt=0
    elif [[ -n $prozent ]] && (( !gewarnt && prozent < SCHWELLE )) \
            && ! pgrep -x hyprlock >/dev/null; then    # gesperrt: warten, bis du da bist
        # Klappt es nicht (z. B. ist er gerade schon da), in der naechsten Runde nochmal
        flock -n "$LOCK" python3 "$OVERLAY" \
            "Nur noch $prozent% Akku! Steck mich ans Ladekabel, sonst geht hier gleich das Licht aus." \
            9>&- && gewarnt=1
    fi
    sleep "$INTERVALL" 9>&-
done

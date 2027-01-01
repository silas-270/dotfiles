#!/bin/bash
# Installs the Usenet download on the desktop. Run with: sudo bash install.sh
# Safe to run again. Never starts the tunnel or the client. The client's config is
# only created once /mnt/sigma is mounted, so run this again after that.
set -euo pipefail
[[ $EUID -eq 0 && -n "${SUDO_USER:-}" && "$SUDO_USER" != root ]] || { echo "Bitte mit sudo als normaler Nutzer ausführen"; exit 1; }
cd "$(dirname "$0")"

NZBGET_URL="https://github.com/nzbgetcom/nzbget/releases/download/v26.3/nzbget-26.3-bin-linux.run"
NZBGET_SHA256="6a7f0519cf7deeb59cc1457c87d6efc7f28ef3dd17ed5ddc3be6a698a6093391"
NZBGET_DIR="/opt/nzbget"
DL_DIR="/mnt/sigma/usenet"
USER_HOME="$(getent passwd "$SUDO_USER" | cut -d: -f6)"

dnf install -y wireguard-tools policycoreutils-python-utils
visudo -c -f sudoers-usenet

if [[ ! -x "$NZBGET_DIR/nzbget" ]]; then
    TMP="$(mktemp -d)"
    trap 'rm -rf "$TMP"' EXIT
    curl -fsSL -o "$TMP/nzbget.run" "$NZBGET_URL"
    echo "$NZBGET_SHA256  $TMP/nzbget.run" | sha256sum -c -
    sh "$TMP/nzbget.run" --destdir "$NZBGET_DIR"
    [[ -x "$NZBGET_DIR/nzbget" ]] || { echo "NZBGet wurde nicht nach $NZBGET_DIR installiert"; exit 1; }
fi
chown -R root:root "$NZBGET_DIR"
# SELinux: the bundled programs must be executable for a system service.
for prog in nzbget unrar unrar7 7za; do
    [[ -e "$NZBGET_DIR/$prog" ]] || continue
    semanage fcontext -a -t bin_t "$NZBGET_DIR/$prog" 2>/dev/null \
        || semanage fcontext -m -t bin_t "$NZBGET_DIR/$prog"
done
restorecon -R "$NZBGET_DIR"
# SELinux: the web UI bridge may listen on its port and connect to NZBGet's port.
setsebool -P systemd_socket_proxyd_bind_any on
setsebool -P systemd_socket_proxyd_connect_any on

install -o root -g root -m 0755 usenet-net /usr/local/sbin/usenet-net
install -o root -g root -m 0755 usenet-import /usr/local/sbin/usenet-import
install -o root -g root -m 0755 usenet-selftest /usr/local/sbin/usenet-selftest
install -o root -g root -m 0755 sigma-setup /usr/local/sbin/sigma-setup
install -o root -g root -m 0755 sigma-root /usr/local/sbin/sigma-root
install -o root -g root -m 0440 sudoers-usenet /etc/sudoers.d/usenet
for unit in usenet-net.service usenet-dl.service usenet-web.socket usenet-web.service; do
    install -o root -g root -m 0644 "$unit" "/etc/systemd/system/$unit"
done
restorecon -R /usr/local/sbin /etc/sudoers.d /etc/systemd/system
install -d -o "$SUDO_USER" -g "$SUDO_USER" -m 0755 "$USER_HOME/.local/bin"
install -o "$SUDO_USER" -g "$SUDO_USER" -m 0755 usenet "$USER_HOME/.local/bin/usenet"
install -o "$SUDO_USER" -g "$SUDO_USER" -m 0755 sigma "$USER_HOME/.local/bin/sigma"
install -o "$SUDO_USER" -g "$SUDO_USER" -m 0755 hub-control "$USER_HOME/.local/bin/hub-control"

# idle-shutdown cannot see connections in the namespace; count a running download as use.
python3 -I - /usr/local/sbin/idle-shutdown "$USER_HOME/idle-shutdown/idle-shutdown" <<'PY'
import sys
marker = "# Usenet download runs in its own network namespace"
block = """# Usenet download runs in its own network namespace, invisible to the port check below.
if [[ -z $reason && -e /run/netns/usenet ]]; then
  [[ -n $(ip netns exec usenet ss -Htn state established '( dport = :563 )' 2>/dev/null) ]] && reason="usenet download active"
fi

"""
anchor = "# Busy computing"
for path in sys.argv[1:]:
    with open(path) as f:
        text = f.read()
    if marker in text:
        continue
    if text.count(anchor) != 1:
        sys.exit(f"idle-shutdown: anchor not found in {path}")
    with open(path, "w") as f:
        f.write(text.replace(anchor, block + anchor))
PY

# "usenet autooff": power off once the queue has run empty, instead of after IDLE_MIN.
python3 -I - /usr/local/sbin/idle-shutdown /usr/local/bin/idle-shutdown "$USER_HOME/idle-shutdown/idle-shutdown" <<'PY'
import sys
marker = "# Usenet auto-off"
block = """# Usenet auto-off (usenet autooff): power off once the queue has run empty and nobody uses the machine.
# Armed only after something was queued, so it can be switched on before adding downloads.
AUTOOFF=/run/usenet-autooff
AUTOOFF_ARMED=/run/usenet-autooff.armed
if [[ ! -e $AUTOOFF || ! -e /run/netns/usenet ]]; then
  rm -f "$AUTOOFF" "$AUTOOFF_ARMED"
else
  queued=$(sed -n 's/^ControlPassword=\\(.*\\)$/user = "nzbget:\\1"/p' /mnt/sigma/usenet/nzbget.conf 2>/dev/null \\
    | ip netns exec usenet curl -s -m 5 -K - http://127.0.0.1:6789/jsonrpc/listgroups 2>/dev/null \\
    | jq -er '.result | length' 2>/dev/null)
  if [[ $queued =~ ^[1-9] ]]; then
    : > "$AUTOOFF_ARMED"
  elif [[ $queued == 0 && -e $AUTOOFF_ARMED && -z $reason ]]; then
    [[ -n $DRY_RUN ]] && { echo "QUEUE FINISHED: would power off"; exit 0; }
    rm -f "$AUTOOFF" "$AUTOOFF_ARMED"
    logger -t idle-shutdown "usenet queue finished -> poweroff"
    systemctl poweroff
    exit 0
  fi
fi

"""
anchor = "now=$(date +%s)"
for path in sys.argv[1:]:
    with open(path) as f:
        text = f.read()
    if marker in text:
        continue
    if text.count(anchor) != 1:
        sys.exit(f"idle-shutdown: anchor not found in {path}")
    with open(path, "w") as f:
        f.write(text.replace(anchor, block + anchor))
PY

systemctl daemon-reload

if mountpoint -q /mnt/sigma; then
    install -d -o "$SUDO_USER" -g "$SUDO_USER" -m 0750 "$DL_DIR"
    if [[ ! -e "$DL_DIR/nzbget.conf" ]]; then
        PASSWORD="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
        # Keep the installer's own paths to its web UI, unrar, 7za and certificates.
        python3 -I - "$NZBGET_DIR/nzbget.conf" "$DL_DIR/nzbget.conf" "$NZBGET_DIR" "$DL_DIR" "$PASSWORD" <<'PY'
import sys
src, dst, app, main, password = sys.argv[1:6]
settings = {
    "MainDir": main,
    "DestDir": "${MainDir}/dst",
    "InterDir": "${MainDir}/inter",
    "NzbDir": "${MainDir}/nzb",
    "QueueDir": "${MainDir}/queue",
    "TempDir": "${MainDir}/tmp",
    "ScriptDir": "${MainDir}/scripts",
    "LogFile": "${MainDir}/nzbget.log",
    "LockFile": "",
    "ControlIP": "127.0.0.1",
    "ControlPort": "6789",
    "SecureControl": "no",
    "ControlUsername": "nzbget",
    "ControlPassword": password,
    "RestrictedUsername": "",
    "AddUsername": "",
    # The web UI bridge connects from 127.0.0.1; without this, it needs no password.
    "AuthorizedIP": "",
    "UpdateCheck": "none",
    "DiskSpace": "2000",
}
lines = open(src).read().splitlines()
kept = [l for l in lines if l.split("=", 1)[0].strip() not in settings]
# ${AppDir} is the folder of the running binary, so these stay valid.
kept += [f"{k}={v}" for k, v in settings.items()]
with open(dst, "w") as f:
    f.write("\n".join(kept) + "\n")
PY
        chown "$SUDO_USER:$SUDO_USER" "$DL_DIR/nzbget.conf"
        chmod 0600 "$DL_DIR/nzbget.conf"
    fi
    for dir in dst inter nzb queue tmp scripts; do
        install -d -o "$SUDO_USER" -g "$SUDO_USER" -m 0750 "$DL_DIR/$dir"
    done
    restorecon -R "$DL_DIR"
    echo "NZBGet-Konfiguration liegt in $DL_DIR."
else
    echo "/mnt/sigma ist noch nicht eingehängt: install.sh danach noch einmal ausführen."
fi

echo "Installiert. Tunnel und NZBGet laufen nicht."
[[ -r /etc/usenet-dl/usenet0.conf ]] || echo "Noch offen: sudo usenet-import <config.conf>"

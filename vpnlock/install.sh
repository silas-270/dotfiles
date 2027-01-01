#!/bin/bash
# Installs the VPN lock. Run with: sudo bash install.sh
# Removes the old Proton firewall table if it is loaded. Never turns the lock on.
set -euo pipefail
[[ $EUID -eq 0 && -n "${SUDO_USER:-}" && "$SUDO_USER" != root ]] || { echo "Bitte mit sudo als normaler Nutzer ausführen"; exit 1; }
cd "$(dirname "$0")"

pacman -S --needed --noconfirm tinyproxy nzbget unrar
visudo -c -f sudoers-vpnlock
id tinyproxy >/dev/null

getent group vpnlock >/dev/null || groupadd --system vpnlock
usermod -aG vpnlock "$SUDO_USER"
getent group vpnlock-dl >/dev/null || groupadd --system vpnlock-dl

# Old lock mode, if it is still active
nft delete table inet vpnlock 2>/dev/null || true
rm -f /run/vpnlock/active /run/vpnlock/apiv4 /run/vpnlock/apiv6

install -d -o root -g root -m 0755 /etc/vpnlock
install -o root -g root -m 0644 tinyproxy.conf /etc/vpnlock/tinyproxy.conf
install -o root -g root -m 0644 nsswitch-proxy.conf /etc/vpnlock/nsswitch.conf
[[ -e /etc/vpnlock/allowlist ]] || install -o root -g root -m 0644 allowlist /etc/vpnlock/allowlist

install -o root -g root -m 0755 vpnlock-root /usr/local/bin/vpnlock-root
install -o root -g root -m 0755 vpnlock-import /usr/local/bin/vpnlock-import
install -o root -g root -m 0755 vpnlock-selftest /usr/local/bin/vpnlock-selftest
install -o root -g root -m 0440 sudoers-vpnlock /etc/sudoers.d/vpnlock
install -o root -g root -m 0644 vpnlock-proxy.service /etc/systemd/system/vpnlock-proxy.service
install -o root -g root -m 0644 vpnlock-guard.service /etc/systemd/system/vpnlock-guard.service
install -o root -g root -m 0644 vpnlock-dl.service /etc/systemd/system/vpnlock-dl.service

USER_HOME="$(getent passwd "$SUDO_USER" | cut -d: -f6)"
SIGMA="/mnt/vault/Sigma"
DL_DIR="$SIGMA/Usenet"
mountpoint -q /mnt/vault || { echo "Vault ist nicht eingehängt – Abbruch"; exit 1; }
if [[ -n "$(pgrep -G vpnlock || true)" ]] || systemctl is-active -q vpnlock-dl.service || nft list table inet vpnlock >/dev/null 2>&1; then
    echo "Erst 'vpnlock off' ausführen und anon schließen – Abbruch"; exit 1
fi
for dir in "$SIGMA" "$DL_DIR" "$SIGMA/chrome" "$SIGMA/downloads" "$SIGMA/logs"; do
    install -d -o "$SUDO_USER" -g "$SUDO_USER" -m 0700 "$dir"
done

# Move everything that used to live in the home directory, then remove it there.
if [[ -d "$USER_HOME/Usenet" ]]; then
    cp -a "$USER_HOME/Usenet/." "$DL_DIR/"
    sed -i "s#^MainDir=.*#MainDir=$DL_DIR#" "$DL_DIR/nzbget.conf"
    rm -rf -- "$USER_HOME/Usenet"
fi
if [[ -d "$USER_HOME/.chrome-lock" && ! -e "$SIGMA/chrome/profile" ]]; then
    cp -a "$USER_HOME/.chrome-lock" "$SIGMA/chrome/profile"
    rm -rf -- "$USER_HOME/.chrome-lock"
fi
rm -f -- "$USER_HOME/.cache/chrome-anon.log" "$USER_HOME/.cache/vpnlock-selftest.txt"

if [[ ! -e "$DL_DIR/nzbget.conf" ]]; then
    PASSWORD="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
    sed "s/__CONTROL_PASSWORD__/$PASSWORD/" nzbget-base.conf > "$DL_DIR/nzbget.conf"
    chown "$SUDO_USER:$SUDO_USER" "$DL_DIR/nzbget.conf"
    chmod 0600 "$DL_DIR/nzbget.conf"
fi

USER_BIN="$USER_HOME/.local/bin"
install -o "$SUDO_USER" -g "$SUDO_USER" -m 0755 vpnlock "$USER_BIN/vpnlock"
install -o "$SUDO_USER" -g "$SUDO_USER" -m 0700 chrome-anon "$USER_BIN/chrome-anon"

systemctl daemon-reload
systemctl enable vpnlock-guard.service
systemctl restart vpnlock-guard.service

echo "Installiert. Dauerschutz aktiv, Lock aus."
[[ -r /etc/vpnlock/vpnlock0.conf ]] || echo "Noch offen: sudo vpnlock-import <config.conf> <Zeitzone>"

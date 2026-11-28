#!/usr/bin/env bash
# Runs a command (a throwaway harness, a timing run, any filemar binary started by Claude) cut off from the user's
# desktop and home, Linux only:
# - HOME, XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_CACHE_HOME, XDG_STATE_HOME, XDG_RUNTIME_DIR, TMPDIR and
#   FILEMAR_CONFIG_DIR point into a new temp folder; settings, autostart entries, mimeapps.list, desktop entries,
#   exports and caches land there and are deleted with it.
# - No display and no D-Bus: DISPLAY, WAYLAND_DISPLAY and the session's activation variables are unset, both bus
#   addresses point at a socket that does not exist, so no program started by the command can open a window, and no
#   portal, tray, notification, udisks mount or settings daemon is reached.
# - Stubs first on PATH for every program filemar starts by name that acts outside the process (openers, browsers,
#   terminals, elevation, desktop databases, D-Bus tools, network and sync tools): each only appends its name and
#   arguments to the calls log and exits (0; curl and wget 7, ssh 255, as without a network). TERMINAL, BROWSER and
#   SSH_AUTH_SOCK are unset, so no other program is chosen through them.
# - A guard: the user's real mimeapps.list files, autostart folder, desktop entries, GTK bookmarks, filemar settings
#   and the default application for folders are read before and after; any difference fails the run (exit 3) and is
#   listed.
#
# Usage: scripts/sandbox.sh [--keep] [--calls <file>] -- <command> [args...]
#   --keep          keep the temp folder (its path is printed) instead of deleting it
#   --calls <file>  where the stubs log their calls (default: calls.log in the temp folder, printed at the end)
# Exit code: the command's, or 3 when the guard found a change in the real home.
set -euo pipefail

keep=0
calls=""
while [ $# -gt 0 ]; do
    case "$1" in
        --keep) keep=1; shift ;;
        --calls) calls="$2"; shift 2 ;;
        --) shift; break ;;
        *) echo "unknown option: $1 (usage: scripts/sandbox.sh [--keep] [--calls <file>] -- <command> ...)" >&2; exit 2 ;;
    esac
done
if [ $# -eq 0 ]; then
    echo "usage: scripts/sandbox.sh [--keep] [--calls <file>] -- <command> [args...]" >&2
    exit 2
fi

real_home="$HOME"
real_config="${XDG_CONFIG_HOME:-$real_home/.config}"
real_data="${XDG_DATA_HOME:-$real_home/.local/share}"

# The user's state the command must not change: one line per file (its hash, or "missing") and the default
# application for folders as xdg-mime reports it.
snapshot() {
    local f
    for f in "$real_config/mimeapps.list" "$real_data/applications/mimeapps.list" \
        "$real_config/gtk-3.0/bookmarks" "$real_config/filemar/settings.toml" \
        "$real_config/autostart"/*.desktop "$real_data/applications"/*.desktop "$real_data/applications"/*.cache; do
        if [ -e "$f" ]; then
            echo "$(sha256sum < "$f" | cut -c1-16) $f"
        elif [[ "$f" != *"*"* ]]; then
            echo "missing $f"
        fi
    done
    if command -v xdg-mime >/dev/null; then
        echo "xdg-mime inode/directory: $(xdg-mime query default inode/directory 2>/dev/null || true)"
    fi
}

root="$(mktemp -d "${TMPDIR:-/tmp}/filemar-sandbox.XXXXXX")"
before="$(snapshot)"
cleanup() {
    if [ "$keep" = 1 ]; then
        echo "sandbox: kept $root" >&2
    else
        rm -rf "$root"
    fi
}
trap cleanup EXIT

home="$root/home"
mkdir -p "$home/.config" "$home/.local/share" "$home/.local/state" "$home/.cache" "$root/runtime" "$root/tmp" \
    "$root/stubs" "$root/filemar-config"
chmod 700 "$root/runtime"
[ -n "$calls" ] || calls="$root/calls.log"
: >> "$calls"

stub() { # name exit-code
    printf '#!/bin/sh\n# Sandbox stub: starts nothing, only logs the call.\necho "%s $*" >> "%s"\nexit %s\n' \
        "$1" "$calls" "$2" > "$root/stubs/$1"
    chmod +x "$root/stubs/$1"
}
for name in xdg-open xdg-mime xdg-settings xdg-email xdg-terminal-exec xdg-desktop-menu xdg-icon-resource gio \
    exo-open kde-open kde-open5 kioclient kioclient5 gnome-open gvfs-open gtk-launch update-desktop-database \
    update-mime-database notify-send pkexec sudo doas dbus-send gdbus busctl udisksctl gsettings dconf xfconf-query \
    systemctl loginctl sensible-browser x-www-browser www-browser firefox chromium chromium-browser google-chrome \
    rsync ssh-add ssh-agent x-terminal-emulator kgx gnome-terminal ptyxis konsole xfce4-terminal kitty alacritty \
    foot wezterm ghostty tilix terminator xterm; do
    stub "$name" 0
done
stub curl 7
stub wget 7
stub ssh 255

unset DISPLAY WAYLAND_DISPLAY DESKTOP_STARTUP_ID XDG_ACTIVATION_TOKEN TERMINAL BROWSER SSH_AUTH_SOCK \
    SESSION_MANAGER FILEMAR_TRACE
status=0
HOME="$home" XDG_CONFIG_HOME="$home/.config" XDG_DATA_HOME="$home/.local/share" XDG_CACHE_HOME="$home/.cache" \
    XDG_STATE_HOME="$home/.local/state" XDG_RUNTIME_DIR="$root/runtime" TMPDIR="$root/tmp" \
    FILEMAR_CONFIG_DIR="$root/filemar-config" PATH="$root/stubs:$PATH" \
    DBUS_SESSION_BUS_ADDRESS="unix:path=$root/no-bus" DBUS_SYSTEM_BUS_ADDRESS="unix:path=$root/no-bus" \
    "$@" || status=$?

after="$(snapshot)"
if [ "$before" != "$after" ]; then
    echo "sandbox: the real home changed during the run:" >&2
    diff <(echo "$before") <(echo "$after") >&2 || true
    exit 3
fi
echo "sandbox: real home unchanged; stub calls: $(wc -l < "$calls")" >&2
cut -d' ' -f1 "$calls" | sort | uniq -c >&2
exit "$status"

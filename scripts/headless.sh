#!/usr/bin/env bash
# Runs filemar invisibly in a headless sway compositor (Linux, Wayland) for checks without touching the desktop:
# own Wayland socket, no window on any monitor, input only reaches the headless session.
#
#   scripts/headless.sh start [WxH]     start the headless compositor (default 1600x1000)
#   scripts/headless.sh run [--fresh] [args]  start target/debug/filemar in it (config copy, single instance off,
#                                       own D-Bus session; --fresh: without the saved windows and tabs)
#   scripts/headless.sh shot [file]     screenshot (default: $STATE/shot.png), prints the path
#   scripts/headless.sh key <wtype args>  keys, e.g. key -M ctrl -k comma -m ctrl   or   key "text"
#   scripts/headless.sh click X Y [right]  move the pointer to X,Y (pixels) and click
#   scripts/headless.sh move X Y        move the pointer only (hover)
#   scripts/headless.sh pointer CMD...  raw tools/vpointer commands: move X Y, down/up/click left|right|middle|back|forward, wheel N, sleep MS
#   scripts/headless.sh kill            stop filemar
#   scripts/headless.sh dir             print the state folder
#   scripts/headless.sh stop            stop filemar and the compositor
#
# FILEMAR_HEADLESS_BIN overrides the binary (e.g. target/release/filemar). Needs sway, grim, wtype; the pointer is tools/vpointer (built on first use). State lives in $FILEMAR_HEADLESS_DIR (default $XDG_RUNTIME_DIR/filemar-headless, else /tmp/filemar-headless-<uid>), a folder of this user alone: it holds a copy of the configuration.
set -euo pipefail

if [[ -n "${FILEMAR_HEADLESS_DIR:-}" ]]; then
    STATE="$FILEMAR_HEADLESS_DIR"
elif [[ -n "${XDG_RUNTIME_DIR:-}" ]]; then
    STATE="$XDG_RUNTIME_DIR/filemar-headless"
else
    STATE="/tmp/filemar-headless-$(id -u)"
fi
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$STATE"
# Fails (and stops the script) when somebody else created the folder first.
chmod 700 "$STATE"

socket() {
    [[ -f "$STATE/socket" ]] || { echo "not started (scripts/headless.sh start)" >&2; exit 1; }
    cat "$STATE/socket"
}

swaysock() {
    ls "$XDG_RUNTIME_DIR"/sway-ipc.*."$(cat "$STATE/sway.pid")".sock
}

case "${1:-}" in
dir)
    echo "$STATE"
    ;;
start)
    size="${2:-1600x1000}"
    if [[ -f "$STATE/sway.pid" ]] && kill -0 "$(cat "$STATE/sway.pid")" 2>/dev/null; then
        echo "already running on $(socket)"
        exit 0
    fi
    printf 'output HEADLESS-1 resolution %s scale 1\ndefault_border none\nseat seat0 hide_cursor 0\n' "$size" \
        > "$STATE/sway.conf"
    before="$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' || true)"
    WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
        setsid sway -c "$STATE/sway.conf" > "$STATE/sway.log" 2>&1 &
    echo $! > "$STATE/sway.pid"
    for _ in $(seq 50); do
        after="$(ls "$XDG_RUNTIME_DIR" | grep -E '^wayland-[0-9]+$' || true)"
        new="$(comm -13 <(echo "$before") <(echo "$after") | head -1)"
        [[ -n "$new" ]] && break
        sleep 0.1
    done
    [[ -n "${new:-}" ]] || { echo "sway did not start, see $STATE/sway.log" >&2; exit 1; }
    echo "$new" > "$STATE/socket"
    echo "headless sway on $new"
    ;;
run)
    shift
    config="$STATE/config"
    if [[ "${1:-}" == --fresh ]]; then
        shift
        rm -f "$config/session.json"
    fi
    if [[ ! -d "$config" ]]; then
        mkdir -p "$config"
        cp -r "${XDG_CONFIG_HOME:-$HOME/.config}/filemar/." "$config/" 2>/dev/null || true
    fi
    # Never hand folders to a filemar running on the desktop.
    if [[ -f "$config/settings.toml" ]] && grep -q '^single_instance' "$config/settings.toml"; then
        sed -i 's/^single_instance = .*/single_instance = false/' "$config/settings.toml"
    else
        echo 'single_instance = false' >> "$config/settings.toml"
    fi
    # A session bus of its own: desktop portals (file dialogs) and other D-Bus services of the desktop must not
    # open anything on the user's screen.
    dbus=()
    command -v dbus-run-session > /dev/null && dbus=(dbus-run-session --)
    WAYLAND_DISPLAY="$(socket)" DISPLAY= FILEMAR_CONFIG_DIR="$config" \
        setsid "${dbus[@]}" "${FILEMAR_HEADLESS_BIN:-$ROOT/target/debug/filemar}" "$@" > "$STATE/filemar.log" 2>&1 &
    echo $! > "$STATE/filemar.pid"
    echo "filemar started (log: $STATE/filemar.log, config: $config)"
    ;;
shot)
    file="${2:-$STATE/shot.png}"
    WAYLAND_DISPLAY="$(socket)" grim "$file"
    echo "$file"
    ;;
key)
    shift
    # The headless seat has no keyboard until wtype creates a virtual one: give the client time to bind it.
    WAYLAND_DISPLAY="$(socket)" wtype -s 600 "$@" -s 150
    ;;
move | click | pointer)
    vp="$ROOT/tools/vpointer/target/release/vpointer"
    [[ -x "$vp" ]] || cargo build --quiet --release --locked --manifest-path "$ROOT/tools/vpointer/Cargo.toml"
    size="$(sed -n 's/^output HEADLESS-1 resolution \([0-9]*\)x\([0-9]*\).*/\1 \2/p' "$STATE/sway.conf")"
    case "$1" in
    move) cmds=(move "$2" "$3") ;;
    click) cmds=(move "$2" "$3" click "${4:-left}") ;;
    pointer) shift; cmds=("$@") ;;
    esac
    # shellcheck disable=SC2086
    WAYLAND_DISPLAY="$(socket)" "$vp" $size "${cmds[@]}"
    ;;
kill)
    # The whole process group: filemar, its plugin host and the session bus.
    [[ -f "$STATE/filemar.pid" ]] && kill -- "-$(cat "$STATE/filemar.pid")" 2>/dev/null || true
    rm -f "$STATE/filemar.pid"
    ;;
stop)
    "$0" kill
    [[ -f "$STATE/sway.pid" ]] && kill "$(cat "$STATE/sway.pid")" 2>/dev/null || true
    rm -f "$STATE/sway.pid" "$STATE/socket"
    ;;
*)
    sed -n '2,18p' "$0"
    exit 1
    ;;
esac

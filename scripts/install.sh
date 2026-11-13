#!/usr/bin/env bash
# Installs filemar on Linux (any distribution: Arch, Debian/Ubuntu, Fedora, openSUSE, ...).
# filemar is one program file plus its plugin host (filemar-plugin-host, next to it); this puts both on the PATH,
# puts filemar's own plugins into <prefix>/lib/filemar/plugins (they come with filemar and are off until turned on
# in Settings → Plugins, or with --enable-plugins) and adds a menu entry and an icon.
#
#   ./install.sh                 install for the current user (~/.local; filemar can update itself there)
#   sudo ./install.sh --system   install for all users (/usr/local; updated by running a newer install.sh)
#   ./install.sh --uninstall     remove it again (add --system for a system install); settings stay
#
# Options:
#   --user | --system   where to install (default: --user, or --system when run as root)
#   --prefix DIR        install below DIR instead (bin/, lib/filemar/, share/applications/, share/icons/)
#   --binary FILE       the filemar program to install (default: ./filemar next to this script); the plugin host
#                       and the plugins (plugins/) are taken from the same folder
#   --enable-plugins    turn the plugins that come with filemar on (for every user of this install; a user's own
#                       choice in Settings → Plugins wins); without it an earlier choice stays, a new install has
#                       them off
#   --uninstall         remove filemar from the chosen place, and its autostart and folder association
#   --no-deps           skip the check for the system libraries filemar loads at run time
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mode=""
prefix=""
binary=""
uninstall=0
check_deps=1
enable_plugins=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --user) mode=user ;;
        --system) mode=system ;;
        --prefix | --binary)
            [[ $# -ge 2 ]] || { echo "$1 needs a value" >&2; exit 2; }
            [[ "$1" == --prefix ]] && prefix="$2" || binary="$2"
            shift
            ;;
        --uninstall) uninstall=1 ;;
        --no-deps) check_deps=0 ;;
        --enable-plugins) enable_plugins=1 ;;
        -h | --help) sed -n '2,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
    esac
    shift
done

[[ "$(uname -s)" == Linux ]] || { echo "install.sh is for Linux" >&2; exit 1; }
[[ -n "$mode" ]] || { [[ "$(id -u)" == 0 ]] && mode=system || mode=user; }

if [[ -n "$prefix" ]]; then
    bin_dir="$prefix/bin"
    data_dir="$prefix/share"
elif [[ "$mode" == system ]]; then
    bin_dir=/usr/local/bin
    data_dir=/usr/local/share
else
    [[ "$(id -u)" != 0 ]] || { echo "--user as root would install into root's home; use --system" >&2; exit 1; }
    bin_dir="$HOME/.local/bin"
    data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
fi
# A filemar in <prefix>/bin reads the plugins that come with it from <prefix>/lib/filemar/plugins.
lib_dir="$(dirname "$bin_dir")/lib/filemar"
plugins_dir="$lib_dir/plugins"
app_dir="$data_dir/applications"
icon_dir="$data_dir/icons/hicolor/256x256/apps"
exe="$bin_dir/filemar"
host_exe="$bin_dir/filemar-plugin-host"
desktop="$app_dir/filemar.desktop"
icon="$icon_dir/filemar.png"

# Fails early with a clear message instead of halfway through the copy.
writable() {
    local dir="$1"
    while [[ ! -d "$dir" ]]; do dir="$(dirname "$dir")"; done
    [[ -w "$dir" ]] || { echo "no write access to $1 – run with sudo, or install with --user" >&2; exit 1; }
}

refresh_caches() {
    command -v update-desktop-database > /dev/null && update-desktop-database -q "$app_dir" 2> /dev/null || true
    if command -v gtk-update-icon-cache > /dev/null && [[ -f "$data_dir/icons/hicolor/index.theme" ]]; then
        gtk-update-icon-cache -q -t "$data_dir/icons/hicolor" 2> /dev/null || true
    fi
}

# What filemar's settings set up for the user running this: the autostart entry and "Open folders with filemar"
# (filemar.desktop as the default for folders in mimeapps.list; it leaves the line, a line left empty goes).
remove_user_integration() {
    local config="${XDG_CONFIG_HOME:-$HOME/.config}"
    local autostart="$config/autostart/filemar.desktop"
    if [[ -f "$autostart" ]]; then
        rm -f "$autostart"
        echo "removed $autostart"
    fi
    local mimeapps="$config/mimeapps.list"
    if [[ -f "$mimeapps" ]] && grep -Eq '^inode/directory=(.*;)?filemar\.desktop(;|$)' "$mimeapps"; then
        sed --follow-symlinks -i -E \
            -e '/^inode\/directory=/{s/(=|;)filemar\.desktop(;|$)/\1/;/^inode\/directory=;*$/d}' "$mimeapps"
        echo "folders no longer open with filemar ($mimeapps)"
    fi
}

if [[ "$uninstall" == 1 ]]; then
    remove_user_integration
    found=0
    for f in "$exe" "$host_exe" "$desktop" "$icon"; do
        if [[ -e "$f" ]]; then
            writable "$(dirname "$f")"
            rm -f "$f"
            echo "removed $f"
            found=1
        fi
    done
    if [[ -d "$lib_dir" ]]; then
        writable "$(dirname "$lib_dir")"
        rm -rf "$lib_dir"
        echo "removed $lib_dir"
        found=1
    fi
    [[ "$found" == 1 ]] || { echo "filemar is not installed in $bin_dir (try --user / --system)"; exit 0; }
    refresh_caches
    echo "filemar is uninstalled. Settings and session stay in ${XDG_CONFIG_HOME:-~/.config}/filemar."
    exit 0
fi

# ---- The program ------------------------------------------------------------------------------------------
if [[ -z "$binary" ]]; then
    for candidate in "$here/filemar" "$here/../publish/filemar" "$here/../target/release/filemar"; do
        [[ -f "$candidate" ]] && { binary="$candidate"; break; }
    done
fi
[[ -n "$binary" && -f "$binary" ]] || { echo "no filemar program found (put it next to install.sh or pass --binary)" >&2; exit 1; }
head -c 4 "$binary" | grep -q $'\x7fELF' || { echo "$binary is not a Linux program" >&2; exit 1; }
want_arch="$(uname -m)"
case "$(od -An -tx1 -j18 -N2 "$binary" | tr -d ' ')" in
    3e00) bin_arch=x86_64 ;;
    b700) bin_arch=aarch64 ;;
    *) bin_arch=unknown ;;
esac
[[ "$bin_arch" == unknown || "$bin_arch" == "$want_arch" ]] \
    || { echo "$binary is built for $bin_arch, this machine is $want_arch" >&2; exit 1; }

# A SHA256SUMS.txt next to the program (as in the release archives) is checked when present.
# The plugin host runs the plugins; it lives next to filemar. filemar's own plugins are in plugins/ next to it.
host="$(dirname "$binary")/filemar-plugin-host"
[[ -f "$host" ]] || host=""
plugins_src="$(dirname "$binary")/plugins"
[[ -d "$plugins_src" ]] || plugins_src=""
if [[ -f "$here/SHA256SUMS.txt" && "$binary" == "$here/filemar" ]] && command -v sha256sum > /dev/null; then
    for name in filemar $([[ -n "$host" ]] && echo filemar-plugin-host) $([[ -n "$plugins_src" ]] && echo 'plugins/.*'); do
        (cd "$here" && grep " $name\$" SHA256SUMS.txt | sha256sum -c --quiet -) \
            || { echo "checksum of ${name/'plugins/.*'/a plugin} does not match SHA256SUMS.txt – damaged download?" >&2
                exit 1; }
    done
fi

if pgrep -x filemar > /dev/null 2>&1; then
    echo "Note: filemar is running; the new version is used after it is restarted."
fi

writable "$bin_dir"
writable "$app_dir"
writable "$icon_dir"
mkdir -p "$bin_dir" "$app_dir" "$icon_dir"
# Copy then rename: replaces a running program without "text file busy".
install -m 755 "$binary" "$exe.tmp"
mv -f "$exe.tmp" "$exe"
echo "program:    $exe"
if [[ -n "$host" ]]; then
    install -m 755 "$host" "$host_exe.tmp"
    mv -f "$host_exe.tmp" "$host_exe"
    echo "host:       $host_exe"
else
    echo "plugins:    (no filemar-plugin-host next to the program – plugins will not run)"
fi

# The plugins that come with filemar are replaced as a whole; the setup's choice (setup.toml) stays unless
# --enable-plugins sets it.
if [[ -n "$plugins_src" || "$enable_plugins" == 1 ]]; then
    writable "$lib_dir"
    mkdir -p "$lib_dir"
    rm -rf "$plugins_dir.new" "$plugins_dir.old"
    if [[ -n "$plugins_src" ]]; then
        cp -r "$plugins_src" "$plugins_dir.new"
        chmod -R u=rwX,go=rX "$plugins_dir.new"
        rm -f "$plugins_dir.new/setup.toml"
    else
        cp -r "$plugins_dir" "$plugins_dir.new" 2> /dev/null || mkdir -p "$plugins_dir.new"
    fi
    if [[ "$enable_plugins" == 1 ]]; then
        printf '# Written by install.sh --enable-plugins: the plugins that come with filemar are on.\nenabled = true\n' \
            > "$plugins_dir.new/setup.toml"
    elif [[ -f "$plugins_dir/setup.toml" ]]; then
        cp "$plugins_dir/setup.toml" "$plugins_dir.new/"
    fi
    [[ -d "$plugins_dir" ]] && mv "$plugins_dir" "$plugins_dir.old"
    mv "$plugins_dir.new" "$plugins_dir"
    rm -rf "$plugins_dir.old"
    count="$(find "$plugins_dir" -mindepth 2 -maxdepth 2 -name plugin.toml | wc -l)"
    if grep -qs '^enabled = true' "$plugins_dir/setup.toml"; then
        echo "plugins:    $count in $plugins_dir (on)"
    else
        echo "plugins:    $count in $plugins_dir (off – turn them on in Settings → Plugins)"
    fi
fi

icon_src=""
for candidate in "$here/filemar.png" "$here/../assets/linux/filemar.png"; do
    [[ -f "$candidate" ]] && { icon_src="$candidate"; break; }
done
if [[ -n "$icon_src" ]]; then
    install -m 644 "$icon_src" "$icon"
    echo "icon:       $icon"
else
    echo "icon:       (no filemar.png next to install.sh – the menu entry shows a generic icon)"
fi

# Written here (not copied) so Exec has the full path: ~/.local/bin is not on every desktop's PATH.
cat > "$desktop.tmp" << EOF
[Desktop Entry]
Type=Application
Name=filemar
GenericName=File Manager
Comment=Fast file manager
Exec=$exe %U
Icon=filemar
Terminal=false
Categories=System;FileTools;FileManager;Utility;
MimeType=inode/directory;
StartupNotify=true
StartupWMClass=filemar
Keywords=files;folders;explorer;browser;
EOF
chmod 644 "$desktop.tmp"
mv -f "$desktop.tmp" "$desktop"
echo "menu entry: $desktop"
refresh_caches

# ---- Run-time libraries (loaded with dlopen, so the program file itself needs none of them to start) ---------
if [[ "$check_deps" == 1 ]] && command -v ldconfig > /dev/null; then
    libs="$(ldconfig -p 2> /dev/null || /sbin/ldconfig -p 2> /dev/null || true)"
    missing=()
    has() { grep -q "$1" <<< "$libs"; }
    { has 'libwayland-client\.so' || has 'libX11\.so'; } || missing+=(display)
    has 'libxkbcommon\.so' || missing+=(xkbcommon)
    has 'libX11\.so' && ! has 'libxkbcommon-x11\.so' && missing+=(xkbcommon-x11)
    has 'libvulkan\.so' || missing+=(vulkan)
    command -v fc-match > /dev/null || missing+=(fontconfig)
    { command -v curl > /dev/null || command -v wget > /dev/null; } || missing+=(curl)
    if [[ ${#missing[@]} -gt 0 ]]; then
        family="$(. /etc/os-release 2> /dev/null; echo "${ID:-} ${ID_LIKE:-}")"
        pkgs=()
        for m in "${missing[@]}"; do
            case "$family" in
                *arch*) case "$m" in display) pkgs+=(wayland libx11) ;; xkbcommon) pkgs+=(libxkbcommon) ;;
                    xkbcommon-x11) pkgs+=(libxkbcommon-x11) ;; vulkan) pkgs+=(vulkan-icd-loader) ;;
                    *) pkgs+=("$m") ;; esac; cmd="sudo pacman -S --needed" ;;
                *debian* | *ubuntu*) case "$m" in display) pkgs+=(libwayland-client0 libx11-6) ;;
                    xkbcommon) pkgs+=(libxkbcommon0) ;; xkbcommon-x11) pkgs+=(libxkbcommon-x11-0) ;;
                    vulkan) pkgs+=(libvulkan1) ;; *) pkgs+=("$m") ;; esac; cmd="sudo apt install" ;;
                *fedora* | *rhel* | *suse*) case "$m" in display) pkgs+=(libwayland-client libX11) ;;
                    xkbcommon) pkgs+=(libxkbcommon) ;; xkbcommon-x11) pkgs+=(libxkbcommon-x11) ;;
                    vulkan) pkgs+=(vulkan-loader) ;; *) pkgs+=("$m") ;; esac
                    [[ "$family" == *suse* ]] && cmd="sudo zypper install" || cmd="sudo dnf install" ;;
                *) pkgs+=("$m"); cmd="" ;;
            esac
        done
        echo
        echo "Missing on this system: ${missing[*]}"
        echo "  vulkan is optional (GPU drawing; filemar falls back to the CPU), the others are needed."
        [[ -n "$cmd" ]] && echo "  Install with: $cmd ${pkgs[*]}" || echo "  Install them with your package manager."
    fi
fi

echo
if [[ "$mode" == user && -z "$prefix" && ":$PATH:" != *":$bin_dir:"* ]]; then
    echo "Note: $bin_dir is not on your PATH; the menu entry works, for the shell add it to PATH."
fi
if [[ "$mode" == user && -z "$prefix" ]]; then
    echo "filemar is installed for $(id -un) and updates itself (Help → Check for updates)."
else
    echo "filemar is installed for all users. Updates: run the install.sh of a newer release."
fi
echo "Start it from the menu or with: filemar"
echo "To make it the default file manager: Settings → General → \"Open folders with filemar\"."

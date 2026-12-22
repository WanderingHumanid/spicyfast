#!/usr/bin/env bash
# Rebuild this checkout and install it for the current user.
#
# Usage:
#   ./update.sh
#
# On Linux this installs the binary, launcher and icon and refreshes the
# desktop's search caches, so the app appears in Activities/Kickoff
# search. Run from Git Bash or MSYS2 on Windows it forwards to
# update.ps1, which does the same for Start menu search.
#
# PREFIX changes the binary location (default: ~/.local).
# XDG_DATA_HOME changes where the launcher and icon are installed.
#
# The installed binary, launcher and icon are replaced atomically. A running
# Spotifast keeps its current process and needs a restart to use the new build.

set -euo pipefail

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
cd "$root"

os=$(uname -s)
case "$os" in
    MINGW*|MSYS*|CYGWIN*)
        # Windows shells (Git Bash, MSYS2) run the PowerShell installer,
        # which builds, installs and registers the Start menu shortcut
        # that Windows Search indexes.
        script=$root/update.ps1
        if command -v powershell.exe >/dev/null 2>&1; then
            exec powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$script" "$@"
        elif command -v pwsh.exe >/dev/null 2>&1; then
            exec pwsh.exe -NoProfile -File "$script" "$@"
        else
            echo "No PowerShell was found. Run update.ps1 from PowerShell instead." >&2
            exit 1
        fi
        ;;
    Darwin)
        echo "update.sh installs the Linux desktop build. On macOS, build packaging/macos/bundle.sh instead." >&2
        exit 1
        ;;
    Linux) ;;
    *)
        echo "update.sh installs the Linux desktop build; this system reports '$os'." >&2
        exit 1
        ;;
esac

prefix=${PREFIX:-$HOME/.local}
data_home=${XDG_DATA_HOME:-$HOME/.local/share}

# A relative install location would put the launcher where the running
# desktop session never scans, so search would never find the app.
case "$prefix" in
    /*) ;;
    *) echo "PREFIX must be an absolute path (got '$prefix')." >&2; exit 1 ;;
esac
case "$data_home" in
    /*) ;;
    *) echo "XDG_DATA_HOME must be an absolute path (got '$data_home')." >&2; exit 1 ;;
esac
bin_dir=$prefix/bin
apps_dir=$data_home/applications
icon_dir=$data_home/icons/hicolor/scalable/apps
desktop_source=$root/packaging/applications/spotifast.desktop
icon_source=$root/packaging/icons/spotifast.svg

if command -v mise >/dev/null 2>&1; then
    cargo=(mise exec -- cargo)
else
    cargo=(cargo)
fi

echo "Building Spotifast from $root..."
"${cargo[@]}" build --locked --release

binary=$root/target/release/spotifast
if [ ! -x "$binary" ]; then
    echo "The release build did not produce $binary." >&2
    exit 1
fi

install -d "$bin_dir" "$apps_dir" "$icon_dir"

tmp_bin=
tmp_desktop=
tmp_icon=
cleanup() {
    rm -f -- "${tmp_bin:-}" "${tmp_desktop:-}" "${tmp_icon:-}"
}
trap cleanup EXIT

# Generate and validate the launcher before replacing anything: a
# launcher the desktop rejects must not sit in the applications folder
# with caches built from it, failing only at the very end.
tmp_desktop=$(mktemp "$apps_dir/.spotifast-desktop.XXXXXX")
# Quote the executable path: a PREFIX with spaces is valid in a desktop
# Exec line only when quoted, and quoting a plain path changes nothing.
# Escape for the desktop entry first (backslash and quote are special
# inside its quoted strings, % starts a field code), then for sed (| is
# the delimiter, & and \ are special in the replacement).
exec_path=$bin_dir/spotifast
exec_path=${exec_path//\\/\\\\}
exec_path=${exec_path//\"/\\\"}
exec_path=${exec_path//%/%%}
exec_path=$(printf '%s' "$exec_path" | sed 's/[|&\\]/\\&/g')
sed "s|^Exec=spotifast .*|Exec=\"$exec_path\" %u|" "$desktop_source" > "$tmp_desktop"
if command -v desktop-file-validate >/dev/null 2>&1; then
    if ! desktop-file-validate "$tmp_desktop"; then
        echo "The generated launcher failed validation; nothing was installed." >&2
        exit 1
    fi
fi

# Install beside the destination and rename over it, so an interrupted update
# never leaves a truncated binary, launcher or icon.
tmp_bin=$(mktemp "$bin_dir/.spotifast.XXXXXX")
install -m 0755 "$binary" "$tmp_bin"
mv -f -- "$tmp_bin" "$bin_dir/spotifast"
tmp_bin=

chmod 0644 "$tmp_desktop"
mv -f -- "$tmp_desktop" "$apps_dir/spotifast.desktop"
tmp_desktop=

tmp_icon=$(mktemp "$icon_dir/.spotifast-icon.XXXXXX")
install -m 0644 "$icon_source" "$tmp_icon"
mv -f -- "$tmp_icon" "$icon_dir/spotifast.svg"
tmp_icon=

# Register the spotify: scheme with this desktop, so links open here
# (docs/_guide/getting-started.md documents this as a manual step).
if command -v xdg-mime >/dev/null 2>&1; then
    if xdg-mime default spotifast.desktop x-scheme-handler/spotify 2>/dev/null; then
        : # registered
    else
        printf 'Note: xdg-mime could not register the spotify: scheme; links may open elsewhere.\n'
    fi
fi

# Refresh the desktop's search caches. GNOME and KDE scan the files
# directly and rebuild in the background, so a missing or failed tool is
# not an update failure -- but say so, instead of leaving a stale cache
# looking exactly like a successful refresh.
if command -v update-desktop-database >/dev/null 2>&1; then
    if ! update-desktop-database "$apps_dir" >/dev/null 2>&1; then
        printf 'Note: update-desktop-database failed; the desktop may take a while to notice the launcher.\n'
    fi
fi
icon_theme_dir=$data_home/icons/hicolor
if [ ! -f "$icon_theme_dir/index.theme" ]; then
    # gtk-update-icon-cache needs a theme file; without one it builds
    # nothing and the icon only appears through directory scans.
    mkdir -p "$icon_theme_dir/scalable/apps"
    cat > "$icon_theme_dir/index.theme" <<'EOF'
[Icon Theme]
Name=Hicolor
Comment="User icon theme"
Directories=scalable/apps

[scalable/apps]
Size=128
Context=Applications
Type=Scalable
MinSize=16
MaxSize=256
EOF
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    if ! gtk-update-icon-cache -f -t "$icon_theme_dir" >/dev/null 2>&1; then
        printf 'Note: gtk-update-icon-cache failed; the icon may take a while to appear.\n'
    fi
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    if ! kbuildsycoca6 >/dev/null 2>&1; then
        printf 'Note: kbuildsycoca6 failed; KDE search may need a relogin to list Spotifast.\n'
    fi
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
    if ! kbuildsycoca5 >/dev/null 2>&1; then
        printf 'Note: kbuildsycoca5 failed; KDE search may need a relogin to list Spotifast.\n'
    fi
fi

case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) printf 'Note: %s is not on PATH. Search and the menu launch by absolute path, but terminal and autostart launches need it on PATH.\n' "$bin_dir" ;;
esac

printf 'Installed %s\n' "$("$bin_dir/spotifast" --version)"
printf 'Launcher: %s\n' "$apps_dir/spotifast.desktop"
printf 'Search: type "Spotifast" in Activities or the application launcher; if it is not listed yet, give the desktop a few seconds.\n'
printf 'Restart Spotifast to use the new build.\n'

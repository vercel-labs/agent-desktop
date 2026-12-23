#!/usr/bin/env bash
# session.sh x11|mutter|wayland|sway COMMAND...: runs a command in a private desktop session.
# x11 has a plain window manager, mutter and wayland have GNOME Shell, and sway is a wlroots compositor.
set -euo pipefail
base="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../e2e-linux/session" && pwd)"
kind=${1:-}
wayland=(-u DISPLAY GDK_BACKEND=wayland QT_QPA_PLATFORM=wayland XDG_SESSION_TYPE=wayland)
case "$kind" in
    x11) # agent-desktop can end openbox with a request, so a loop starts it again; the runner reports the end
        # shellcheck disable=SC2016
        again='while :; do openbox --startup "xprop -root -f WM_START 32c -set WM_START $RANDOM"; sleep 0.2; done \
            > /dev/null 2>&1 & exec "$@"'
        session=(--wm -- env DESKTOP_PLATFORM=linux bash -c "$again" openbox-again) ;;
    mutter) # GNOME Shell has a tray only with this extension of Ubuntu
        # shellcheck disable=SC2016
        tray='gsettings set org.gnome.shell enabled-extensions "[\"ubuntu-appindicators@ubuntu.com\"]"; sleep 2; exec "$@"'
        session=(-- bash "$base/private-mutter-shell.sh" -- env DESKTOP_PLATFORM=mutter bash -c "$tray" tray) ;;
    wayland) session=(-- bash "$base/private-wayland-shell.sh" -- env "${wayland[@]}" DESKTOP_PLATFORM=wayland) ;;
    sway) session=(-- bash "$base/private-wlroots-shell.sh" -- env "${wayland[@]}" DESKTOP_PLATFORM=sway) ;;
    *)
        printf 'usage: session.sh x11|mutter|wayland|sway COMMAND...\n' >&2
        exit 2
        ;;
esac
exec bash "$base/private-session.sh" "${session[@]}" "${@:2}"

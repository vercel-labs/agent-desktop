# Linux private sessions and live test gate

This directory runs programs and the ignored Rust live tests inside private, throwaway desktop sessions. Nothing here touches the user's desktop or the live AT-SPI bus.

## Private X11 session

```sh
tests/e2e-linux/session/private-session.sh --wm -- <command> [args...]
```

The session has its own 0700 runtime directory, session bus, Xvfb display and, with `--wm`, openbox. `--screen WxHxD` sets the screen size. `--wm` needs openbox at `$AGENT_DESKTOP_WM_ROOT/usr/bin/openbox` (default root `/`).

## Private Wayland and window-manager sessions

Run these wrappers inside a private session:

```sh
tests/e2e-linux/session/private-session.sh -- tests/e2e-linux/session/private-wayland-shell.sh -- <command> [args...]
tests/e2e-linux/session/private-session.sh -- tests/e2e-linux/session/private-mutter-shell.sh -- <command> [args...]
tests/e2e-linux/session/private-session.sh -- tests/e2e-linux/session/private-wlroots-shell.sh -- <command> [args...]
```

- `private-wayland-shell.sh` starts a headless GNOME Wayland shell and sets `WAYLAND_DISPLAY`. `--no-input` as the first argument skips the step that closes the Overview.
- `private-mutter-shell.sh` starts `gnome-shell --x11` on a private display.
- `private-wlroots-shell.sh` starts a headless `sway` and holds one virtual keyboard (`private-wlroots-keyboard.py`).

## Session base

The runtime directories are made under `$AGENT_DESKTOP_SESSION_BASE`, else `$XDG_RUNTIME_DIR/agent-desktop-sessions`, else `/tmp/agent-desktop-sessions-<uid>`. `runner/session_base.py` refuses an unsafe base and holds the display lock.

## Live test gate

`live_gate.py` builds the Linux libtest binary and runs it on the `openbox`, `mutter` and `wayland` tiers. `live_gate_rules.py` says which test runs on which tier.

```sh
python3 tests/e2e-linux/live_gate.py --jobs 3 --ignored-only --module actions::live --output <new-directory>
```

The `linux-e2e` workflow runs this command and `session/test-private-session.sh`.

## Portable self-tests

These need no Linux session. CI runs them with this command:

```sh
AGENT_DESKTOP_E2E_SKIP_LIVE=1 python3 -I -m unittest discover -s tests/e2e-linux -p 'test_*.py'
```

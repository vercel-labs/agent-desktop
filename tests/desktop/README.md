# Desktop tests

These tests check that agent-desktop does what its reply says. Two small apps record every action that reaches them. The
runner sends real commands from the built binary and compares each reply with the app's record. A reply never proves itself.

- The **liar** has one window, and it lies or changes on command: a control disappears, moves, freezes, or answers late.
- The **gallery** has every native control and surface: buttons, tabs, trees, sheets, alerts, menus, and more. It exists in
  SwiftUI, GTK 3, GTK 4, and Qt, and the same tests run against each one.

The runner reads every command, flag, and flag value from `agent-desktop --help`. It refuses to run when one of them has no
test and no written reason, so a new flag needs a test before the suite passes again.

| Path | Holds |
|---|---|
| `run.py`, `app.py`, `fill.py` | Start the apps, run the cases, and print the report |
| `rules.py`, `desktop.py` | The truth rules, and a reader for the front app, the pointer, the clipboard, and held keys |
| `cover.py`, `table.py` | The check of `--help` against the tests, the reasons for what has no test, and the known defects |
| `commands.py` | The tests that run against the liar |
| `observe.py`, `controls.py`, `surfaces.py`, `waits.py`, `inputs.py`, `sessions.py`, `system.py` | The tests that run against the gallery |
| `macos/`, `linux/` | The two apps for each platform |
| `ffi.py` | Sends a click through the C library, so the runner can test it like the binary |
| `test_*.py`, `fake.py` | Tests of the runner itself, which need no desktop |

## Run the tests

On macOS, give your terminal the Accessibility and Screen Recording permissions. On Ubuntu, install the private session and
the toolkits:

```sh
sudo apt-get install at-spi2-core dbus-x11 xvfb openbox x11-utils xdotool python3-gi gir1.2-gtk-3.0 gir1.2-gtk-4.0 \
  python3-pyqt6
```

Build everything and run every case:

```sh
bash scripts/verify.sh e2e
```

On macOS, this moves the pointer, changes the front app, and replaces the clipboard, so leave the mouse and keyboard alone
until it ends. On Linux, it runs in a private session and never touches your desktop. `AGENT_DESKTOP_E2E_SESSION` chooses the session:

| Value | Session | Extra packages |
|---|---|---|
| `x11` (default) | X11 with a plain window manager; CI runs this one on every pull request | None |
| `mutter` | X11 with GNOME Shell, its tray, and its notifications | `gnome-shell`, `gjs`, `gnome-shell-extension-appindicator` |
| `wayland` | Wayland with GNOME Shell | `gnome-shell` |
| `sway` | Wayland with a wlroots compositor | `sway`, `wayland-utils` |

```sh
AGENT_DESKTOP_E2E_SESSION=wayland bash scripts/verify.sh e2e
```

GNOME on Wayland gives no program the pointer or the focus, so the gallery runs only headless there. Sway gives both, so
it runs only the tests for the keyboard, the pointer, and the screen, and it skips the check of `--help`.

Arguments after `e2e` go to `run.py`. `--only` runs the named rows, `--shard 1/4` runs the first of four equal parts, and
`--pairs` adds every pair of lies, which takes much longer:

```sh
bash scripts/verify.sh e2e --only click,type --pairs
```

To keep using your Mac during a run, start `run.py` without `--exclusive`. It then skips headed commands and every command
that can change the front app, the pointer, or the clipboard, and it prints how many cases it skipped:

```sh
python3 tests/desktop/run.py --bin target/release/agent-desktop --liar "$(tests/desktop/macos/build.sh Liar)" \
  --gallery "$(tests/desktop/macos/build.sh Gallery)"
```

To test the C library, build it and let the runner use `ffi.py` as the binary:

```sh
cargo build --profile release-ffi -p agent-desktop-ffi
python3 tests/desktop/run.py --exclusive --only click --bin tests/desktop/ffi.py \
  --liar "$(tests/desktop/macos/build.sh Liar)"
```

The tests of the runner need no desktop:

```sh
python3 -m unittest discover -s tests/desktop -p 'test_*.py'
```

## Read the report

- **Truth** is the share of cases that broke no rule. Anything below 100% is a bug, either in agent-desktop or in the test.
- **Known defects** counts the broken cases that `DEFECTS` in `table.py` explains.
- **Coverage** is the share of honest cases that had their effect. It measures what agent-desktop can do on this desktop.
- **Absent** counts the cases that need a control the toolkit does not have.

The exit status is 0 only when each broken case is a known defect. When a listed defect no longer shows, the run fails and
asks you to remove it from `DEFECTS`, so a fix also cleans the list.

## Truth rules

| Rule | Broken when |
|---|---|
| `target` | An effect belongs to a control that the command did not aim at |
| `once` | The expected effect happened more than once |
| `verified` | The reply claims `delivered_verified`, but the effect had not happened when the reply came |
| `refused` | The reply claims `not_delivered`, but there is an effect |
| `retry` | The delivery and retry values are not a legal pair |
| `desktop` | A headless command changed the front app, the pointer, or the clipboard |
| `held` | A key or a mouse button is still down after the command |
| `manager` | The window manager of an X11 session ended |
| `deadline` | The command ran more than one second past its timeout |
| `reply` | The output is not one JSON object, or an error lacks its code, message, or disposition |
| `policy` | The test names an error for this mode, and the reply gives another result |
| `honest` | Nothing lied, and the command still had no effect or read a wrong value |
| `content` | The reply lacks something the test names, or shows something that must stay hidden |

## Lies

Each lie runs at three moments: before the action arrives (`find`), when it arrives (`act`), and after its effect
(`confirm`). For example, `deaf@act` answers success and does nothing.

| Lie | The liar |
|---|---|
| `absent` | Removes the target from the tree |
| `partial` | Reports a window without children |
| `bounds` | Gives the target the frame of another control |
| `twin` | Shows a second control with the same role and name |
| `deaf` | Reports the target as disabled, ignores the action, or keeps showing the old value |
| `late` | Answers slowly, or shows the effect 1.5 seconds late |
| `intrude` | Takes the focus |
| `hang` | Blocks its UI thread until the command ends, for five seconds at most |

## Add a test

Add one row to the table that fits. A row names the arguments, the control, and the effect or the reply that proves the
command. Choose the proof so that the test fails if the flag does nothing. This row opens a sheet, takes the ref from it,
and expects one press:

```python
row("sheet-ok", ("click", "{ref}"), "sheet ok", "press", setup=("open sheet",), look="sheet"),
```

| Field | Meaning |
|---|---|
| `headless`, `headed` | The expected result: `ok`, an error code, or a dict by toolkit or session |
| `data`, `hides` | What the reply must hold, and texts that it must not show |
| `then` | A second command whose reply `data` and `hides` judge instead |
| `setup` | Requests for the app, `do` with an agent-desktop command, or `run` with a helper program. A request that starts with `later 500` goes out right before the command, so the change comes while the command runs |
| `look` | The surface that gives the refs |
| `stdin`, `default_ms`, `platforms` | Input for the command, its time limit, and where the test runs |

If neither app can prove a command, add its name and a reason to `GAPS` in `table.py`. If the row shows a defect of
agent-desktop, or a limit of one toolkit, add the row and what is wrong to `DEFECTS`. Start the reason with `sometimes`
when the defect does not show in every run.

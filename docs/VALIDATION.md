# Validation matrix

What has been checked, how, and what could not be. Last updated 2026-12-01 (passport) and 2026-11-20 (the scenario tables) on one machine: a laptop with one internal
display (1920×1080 @ 144 Hz), Fedora 45, niri 26.04-yarro.6, integrated graphics only. Nothing here is a claim about
hardware that was not available.

**Status words.** *Tested here*: done by hand or by script on this machine, result recorded. *Unit-tested*: a test in
the repository covers the logic, not the real environment. *Not tested*: not done; the reason and the manual procedure
are given.

## Machine passport

One row per machine, one dated cell per area. A cell says what was checked and when, or **not tested**; blank rows are the machines yarro has
not been on yet, and a session on such a machine fills its row (the first three rows of the phase plan's validation sessions are
marked 🔑 there). Nothing in a blank cell is a claim.

| Machine | Graphics | Screens | Scale | Suspend | Lid | Audio | Bluetooth | Battery | Install | Update | Uninstall |
|---|---|---|---|---|---|---|---|---|---|---|---|
| ASUS TUF Gaming F15 FX507VV, Intel i7-13620H, 15 GB, Fedora 45, niri 26.04-yarro.6 | Intel UHD (Raptor Lake-P) used; the NVIDIA card is switched off by the firmware, the owner's choice for battery (2026-11-30); `yarro doctor games` explains it | one internal 1920×1080 @ 144 Hz, VRR supported (2026-12-01) | 1.0 only | not tested | not tested | PipeWire + WirePlumber active, volume and mute events seen by the shell (2026-12-01) | controller present and powered; pairing flows unit-tested only | read and shown, charging seen (2026-11-30); charge-limit write explained when refused (unit-tested) | dry run in the gate; `tools/deploy.sh` onto the live session (2026-12-01) | check against GitHub works (2026-11-30); apply from a signed release not run on this machine since 3.3.0 was published | not tested |
| An AMD laptop or desktop | | | | | | | | | | | |
| A virtual machine per distribution (Fedora, Debian/Ubuntu, Arch, openSUSE) | | | | | | | | | | | |
| A machine with an external monitor (VRR, HDMI TV) | | | | | | | | | | | |
| A HiDPI screen (scale 1.5 / 2) | | | | | | | | | | | |
| A machine with only a NVIDIA card | | | | | | | | | | | |

Install and uninstall proof (a recorded file list and an empty diff after uninstall in a throwaway home) is planned work: it needs a VM and
is not part of this table yet.

## Crash and recovery

| Scenario | Status | How | Result |
|---|---|---|---|
| Shell killed (`kill -9`) | Tested here | killed the running shell, timed until it answered again | back in 1.4 s (niri's start loop) |
| Shell killed (`kill -9`), settings kept and the exit recorded | Tested here (2026-12-01) | `tools/resilience.sh`: the real start loop in a nested niri | back in 1.0 s, `shell.json` the same bytes, status 137 written to `shell-exits.log` |
| Three kills in a row | Tested here (2026-12-01) | the same script | the next start is in safe mode (`safe-mode` marker) |
| Leaks over time | Tested here (2026-12-01, 1 minute) | `tools/soak.sh`: 21 rounds of panels in a nested session | PSS 18651 → 18969 kB, threads 19 → 20, files 26 → 29: inside the limits; the day-long run is for the nightly |
| Agents killed (`kill -9`) | Tested here | killed `yarro-agents`, waited 90 s | **failed**: never restarted until the shell restarted. Fixed: the shell checks the service's lock every 20 s and starts it again. Re-tested: back after 18 s. Unit-tested lock logic. |
| Coffee (caffeine) across a shell restart | Tested here | switched on, restarted the shell, checked the logind lock and the state file | kept; unit-tested encode/decode and deadlines |
| Compositor crash and recovery | Not tested | would end the session | manual: `pkill -x niri` from a TTY and check the login screen returns |
| Failed application launch | Not tested | | manual: launch a `.desktop` whose `Exec` is missing from the launcher and the dock, shell must stay up |
| Logout and login | Not tested | would end the session | manual after the next boot |

## Updates and signatures

| Scenario | Status | How | Result |
|---|---|---|---|
| Release signed by the trusted key | Unit-tested with real keys | temporary git repository, `ssh-keygen`, `git verify-tag` | `good:<name>` |
| Signed by a key that is not in the list | Unit-tested with real keys | same | `bad` (a valid signature is not enough) |
| Unsigned tag | Unit-tested with real keys | same | `unsigned` |
| Tag changed after signing | Unit-tested with real keys | rewrote the tag message, re-hashed | does not verify as good |
| No keys known | Unit-tested | | `nokeys` |
| Install despite a failed signature | Built, not tried by hand | log line format unit-tested; the UI says whether the signature is bad or missing; the terminal asks to type INSTALL | decision is appended to `~/.local/state/yarro/update-overrides.log` |
| Published release downloads | Tested here | downloaded `SHA256SUMS` and its signature from the public 3.2.0 release, verified against `keys/allowed_signers` | signature OK; assets listed: archive, six `.deb`, loose binaries |
| Install from the downloaded archive on a clean machine | **Tested in a VM** (2026-12-09) | `tools/vm.sh` (Fedora 45 Cloud, no git, no desktop), the documented one-liner with `--yes` | first run failed (git bootstrap needed a terminal: fixed); then rc=0 from the 3.3.1 release binaries, niri config validates, `yarro doctor` clean apart from no running shell over ssh; first graphical login: bar, dock, clock widget and the first-run setup appear (picture taken with grim in the VM) |
| Failed download, corrupted package, interrupted install | Not tested | | manual: disconnect the network during `yarro update apply`; the previous version must stay usable |
| Rollback | **Tested in a VM** (2026-12-09) | 3.4.1 installed from its release, updated to 3.4.2 through the updater, `yarro update rollback` | back at 3.4.1, the shell running, the install record updated. Automatic go-back when the new shell does not start: logic unit-tested (`must_go_back`), the live path not provoked (no deliberately broken release made) |
| Tampered release archive | **Tested in a VM** (2026-12-09) | one byte of the archive flipped, `install.sh --prebuilt` | «the ready binaries do not match their checksum … nothing was installed» |
| Update of a real 3.3.1 install to yarro through the updater | **Tested in a VM** (2026-12-09), then on the owner's machine | `yarro update apply` from the published release; settings, bar position, wallpaper path, install record, login screen (greetd) moved | found and fixed on the way: the installer's own folder moved while it ran (3.4.0 → 3.4.1), the still-running old shell resetting its settings (3.4.1), the greetd files and the saved original login config (3.4.2) |
| `.rpm` and Arch packages | **Tested** (2026-12-09) | `.rpm` installed/verified/removed on Fedora 45 (VM); Arch package installed and `pacman -Qk` in an Arch container | `.deb` installed earlier only as files; not run on Debian |
| GitHub problem reports | Unit-tested on sample data | | not run against the real repository |
| System updates at restart (PackageKit offline, `yarro-updates`) | **Tested in a VM** (2026-12-09) | `tools/vm.sh`: Fedora 45 Cloud 45-1.4 image (btrfs root, kernel 7.2.11), PackageKit 1.4.1; `check` → `prepare` → `schedule --yes` → restart; run as root over ssh (no desktop session, so the polkit rule for the active session is not covered) | 165 updates incl. kernel and 45 security fixes listed; all downloaded; installed at the restart; kernel 7.3.8 after; `last` says «worked · 165 packages»; next check «up to date» |
| Snapshot before scheduling (snapper) | **Tested in a VM** (2026-12-09) | same VM, `snapper create-config /`, ALLOW_USERS | one «important» snapshot «yarro: before the system update»; two bugs found and fixed there: `prepare` without an earlier check downloaded nothing (now asks itself), `schedule` with nothing downloaded left an orphan snapshot (now refuses first) |
| Restart-time update from a desktop session with windows open | **Tested in a VM** (2026-12-09) | `tools/vm.sh desktop` (virgl GPU, autologin into niri-session, fresh install from the release); as the desktop user through niri (no root, no password: polkit allows the active session), two kitty windows open, restart from the session | 166 packages incl. a new kernel installed at the restart; the desktop came back by itself with the shell; `last` «worked · 166 packages». niri was not in this batch, so «a niri update never closes windows» is still open |

## Files

| Scenario | Status | How | Result |
|---|---|---|---|
| Copy by kernel and by hand, big file | Unit-tested | existing test (40 MB) | passes |
| Replace a file keeps the old one in the trash | Unit-tested | `a_replaced_file_goes_to_the_trash_whole` with its own trash | old content in the trash, new in place |
| Cancel removes the half-written file | Read in the code (audit), not exercised by a test in this pass | | |
| Disk full | Not tested | needs a small filesystem | manual: mount a 2 MB tmpfs and copy a larger file into it; the error must be shown and no partial file left |
| Permission errors | Not tested in this pass | | manual: copy into a read-only folder |
| Network disconnect during a transfer | Not tested | | manual: copy to a mounted network share and cut the link |
| Folder with 30,300 entries | Tested here | opened in the real window, measured | about a second, 0.2 s of CPU, 17-23 MB, no CPU when idle |
| Batch rename: patterns, conflicts, swapping two names, rollback on a failure in the middle | Unit-tested on real files | `xcy-files/src/batch.rs` | all names put back, no content lost; not tried by hand in the window |
| Type filter, archive contents, storage view | Unit-tested; the pictures were rendered and looked at | `kinds.rs`, `archive.rs` (a real tar through `bsdtar`), `storage.rs` | not tried by hand with the keyboard |
| Pause and resume, cancel while paused | Unit-tested | a 200 MB copy stood still while paused and finished after resuming; cancel removed the half file | not tried by hand with the button |
| Idle memory of an empty window | Tested here | `/proc` | 7.7 MB (was 15.1 MB) |

## Widgets

| Scenario | Status | How | Result |
|---|---|---|---|
| Every widget kind at small and large size | Unit-tested by pictures | 16 extra golden pictures (`tools/golden.sh`), pixel-identical across the registry and option-schema refactors | unchanged |
| Option schema (panel, menu, click cycling) | Unit-tested | `widgetkind.rs` tests: options and order per kind, cycling and wrap | passes |
| Layouts: parse, positions, save/load, backup round trip | Unit-tested | `layouts.rs` tests | passes |
| Applying, restoring and saving a layout through the settings window | Verified (tools/e2e.sh layouts) | the real shell in a nested niri: apply Reef, save, put it back; the e2e run found that saved layouts went to `~/.config/layouts` (fixed) | `tools/e2e.sh layouts` |
| Cost of widgets | Tested here | nested fixtures 0 / 1 / 3 / 8 widgets | PSS 8.9 / 9.4 / 9.7 / 10.6 MB, anonymous memory flat at 3.1-3.2 MB, 4 wakeups/s in every case |
| Layout on a different resolution or a second monitor | Not tested | fractions of the monitor are unit-tested; no second display | manual: apply a layout, change the scale in settings → screens |

## Panels, bar and island

| Scenario | Status | How | Result |
|---|---|---|---|
| Widget panel styles (glass, frost, solid, pixel, outline, glow) and trims | Tested here by pictures | rendered offscreen and zoomed 3× on a bright and a dark background; `tools/widget-audit.sh` (39 cards) in the gate | clean corners, no stray pixels, no content outside cards |
| Changing panel style, trim, roundness, border, shadow or opacity while the desktop runs | Verified in a nested niri (tools/e2e.sh panels); not dragged by hand on the live desktop | clicks and slider values go through the shell's own path and the saved settings are checked | `tools/e2e.sh panels` |
| Island pill and card follow the corner style | Tested here by pictures | `bar:island-*`, `notif:island*` | pixel chamfer in a notched theme |
| Island closing and morphing animation | **Not seen in motion** | logic and pictures only; a frame-by-frame capture of the nested session is polluted by niri's own screenshot notifications | manual |
| Split bar | Tested here by pictures | `bar:split` | three plates; hotplug, a real second monitor and a crowded bar are Not tested |
| Widget gallery and the battery and shortcuts widgets | Tested here by pictures | `settings:widgets-gallery`, `widget:battery-*`, `widget:quick-*` | the shortcuts tiles are not clicked by test |
| Fractional widget placement after a resolution change | Not tested | needs a second resolution; the fractions are unit-tested through layouts | manual: change the scale in settings → screens |
| Keyboard backlight goes out when idle and comes back | **Not tested live**: the laptop was on its charger (policy default is battery only); the decision table is unit-tested | measured saving: about 1.5 W (paired runs) | manual: unplug, wait 20 s, press a key |

## Battery and idle cost

| Scenario | Status | How | Result |
|---|---|---|---|
| Idle cost of the shell (fixtures `minimal`, `realistic`) | Tested here | `tools/budget.sh`: a fresh shell in a nested niri, throwaway home, 35 s after start | 9.0 / 9.8 MB PSS, 5-8 wakeups/s, 0.1-0.4% CPU, 19 threads |
| Idle cost of the live shell | Tested here (report only) | `tools/budget.sh --live` | 12.3 MB, ≈ 12 wakeups/s, 0.3% CPU with two script widgets on; varies with wallpaper and widgets |
| Where the battery power goes | Tested here | RAPL package vs battery, 30 s legs, repeated; powertop 2.15 | package 3.7-5.2 W of 10.4-12.8 W at the battery |
| Refresh rate 144 Hz vs 60 Hz | Tested here | paired legs on battery-minus-package | −0.59 W at 60 Hz (3 of 3 pairs); whole-battery comparison under a live browser was inconclusive |
| Keyboard backlight on vs off | Tested here | interleaved A/B/C, three rounds | −1.5 W off (−2.0 W with powertop tunables, −18%) |
| Powertop tunables | Tested here (runtime only, reverted) | same | −0.48 W |
| Long run (8 h) and login-to-usable time | Not tested | | roadmap Phase 0/1 follow-up |
| Suspend/resume and lid power | Not tested | would suspend the session | manual |

## Display, graphics and laptop

| Scenario | Status | Reason |
|---|---|---|
| Multiple monitors, hotplug | Not tested | one display only. Manual: connect a second display, check the bar, dock and wallpaper on both, unplug it |
| Different refresh rates, fractional scaling | Not tested | one display (144 Hz at scale 1). Manual: set 1.25 and 1.5 scale in settings → screens |
| Hybrid NVIDIA | Not tested | integrated graphics only |
| Fullscreen games, screen recording and sharing | Not tested | manual: share a screen from a browser and check the picker and the indicator |
| Suspend, resume, lid close | Not tested | would suspend the session; manual: close the lid and open it, check the lock screen, night light and caffeine |
| Battery and power profile transitions | Unit-tested | the policy logic; not tried unplugging |
| Night-light schedule | Unit-tested | not watched over a full day |

## Installation

| Scenario | Status | Result |
|---|---|---|
| Update install from this tree on this machine | Tested here | many times; the latest left the shell answering and the settings intact |
| Migration from the old name | Tested here | settings, themes and the niri include line carried over; the old commands and launchers removed afterwards |
| Installer dry runs | Tested here | part of `tools/check.sh` |
| Fresh install on an empty home | Not tested | manual in a VM |
| Uninstall and leftover detection | Not tested | dangerous on the host. Manual in a VM: `./install.sh --uninstall`, then `find ~ -name '*yarro*'` |
| Login screen (greetd, xcy-login) | Installed, not seen running | takes over at the next boot; the start script falls back to the text login if the pixel one fails |

## Bar popups (S2, 2026-12-09)

Each popup has pictures (`yarrod shot popup:…`, in the golden set and in all eight languages by the fit check) and the states below.

| Popup | States with a picture | Failure says why | Notes |
|---|---|---|---|
| Calendar and notifications | month, notification groups, search field (four or more), empty | — | undo for cleared entries (Super+Z), progress cards |
| Sound | outputs, ports, microphone, per-app volumes, muted | — | wheel on the bar icon, middle click mutes |
| Network | list, Wi-Fi password field, connecting, failure | yes: NetworkManager's reason is translated (`nm_reason`: wrong password, out of range, …) | forget and QR sharing are not there (P7) |
| Bluetooth | devices, powered off, no adapter | yes (`bt_err`) | — |
| Music | cover, flat, both, lyrics, plain, minimal, none; shuffle and repeat | lyrics: «no text found» | several players switch by the name |
| Weather | forecast, none | «no place» when the city is unknown | the place comes from the time zone |
| Privacy | camera, microphone, screen use | — | — |
| System | CPU, memory, GPU, disk, processes link | — | — |
| Power profile | profiles, active one | the profile service missing is said | — |
| Tray | icons, menus drawn by the shell | — | overflow menu for many icons: P7 |
| Control panel | tiles (now with «edit the desktop»), failed tile, music | a tile that did not take says so (waiting, failed states) | — |

Not tried: popups on a second monitor, and with a screen reader reading them (the cards are named for it since this pass).

## Keyboard audit by surface (KB, 2026-12-09)

Text fields everywhere (shell, Files, the login screen) use one editing code, `yarro_px::ui::Field::key`: Ctrl+A/C/X/V, Ctrl+Z/Y, word delete and word moves, Ctrl+U; shortcuts by key position, so they work in the Russian and Arabic layouts; a password field is secret (no copy or cut).

| Surface | Keys | Status | Open |
|---|---|---|---|
| Launcher | type, arrows, Enter, Alt+Enter (actions), Esc, letters jump in menus | works | — |
| Power menu | arrows, letters, Enter, Esc; log out/restart/shut down need a second press | works | — |
| Display modes (Super+P) | 1–4, arrows, Enter (keep), Esc (revert) | works | — |
| Wallpaper deck | arrows, Enter, F, S, R, Space, Esc | works | — |
| Notifications | Super+Backspace dismiss, Super+Alt+N open, Super+Shift+Backspace clear, Super+Z undo | works | cards themselves are not focusable |
| History search (calendar popup) | click the field, type, Enter, Esc clears | works | — |
| Settings window | search field, Esc; the keys page records shortcuts | partial | focus order through the controls only with a screen reader on (`a11y`); a keyboard-only way to every row is open |
| Bar and popups | Esc closes a popup | partial | bar modules are not reachable by keys (screen-reader navigation only) |
| Files | shared field editing, Ctrl+A in rename | partly audited | F2, Ctrl+F, Del, Menu key not re-checked this pass |
| Screenshot overlay | arrows move, Shift ×10, Ctrl resizes, Tab modes, Enter/Space, Esc | works | — |
| Colour picker | click/Enter, arrows (Shift ×10), Tab format, 1–9, A, Esc | works | — |
| Login screen | type, Enter, Esc, Up/Down users, Ctrl+A/U | works | tried offscreen and in the VM install only, not typed at a real greetd |
| Viewer, player, monitor, Minnow settings | — | not audited | next pass |

## Findings recorded so far

| # | Level | Finding | State |
|---|---|---|---|
| 1 | P1 | `yarro-agents` was not restarted when it died | fixed and re-tested |
| 2 | P1 | Open-ended caffeine was forgotten at every shell restart | fixed and tested |
| 3 | P1 | After the rename, a config marked `// YAMI` was treated as the user's own, so fastfetch kept an old short config | fixed |
| 4 | P1 | The rename damaged credit lines (the upstream was called "yarro") in the READMEs and in every language | fixed |
| 5 | P2 | Break-glass install left no record and did not say whether the signature was bad or missing | fixed (log, wording, typed confirmation) |
| 6 | P2 | The test suite writes into the real state folder (for example the update keys file) | fixed 2026-11-22: `tools/test.sh` runs the tests in a throwaway home and checks the real update-keys file did not change; the gate uses it |
| 7 | P2 | The window title shows "yarro 0.1.0" while the release is 3.2.0 | open: two numbering schemes |
| 8 | P2 | No screen-reader support: the interface is drawn by hand and exposes nothing to assistive tools | open, large |
| 9 | P2 | Arabic is about 40% translated and layouts are not mirrored | open |
| 10 | P2 | README pictures were Yami's author's desktop | fixed: `tools/readme-shots-offline.sh` renders yarro's own from the real drawing code |
| 11 | P2 | Opening the launcher re-read every `.desktop` file; animated surfaces redrew at the display's full rate (144 Hz) | fixed: cached by folder time, capped near 70 fps; 88 to 50 ms CPU per open/close, measured |
| 12 | P2 | No comparison of rendered pictures | fixed: `tools/golden.sh` in the gate, 134 pictures |
| 13 | note | Files has an editable path, filter and search already; an old audit note said they did not | corrected in `xcy-files/AUDIT.md` |
| 14 | P2 | Settings had no place for health and no short description per tab; deep tabs mixed with everyday ones | fixed: five groups, descriptions, «essentials only», a status tab |
| 15 | P2 | Files lacked batch rename, a type filter, archive contents, pause and a storage view | added with tests |
| 16 | P2 | The idle budget measured the live desktop, so it failed or passed for reasons unrelated to the code (a bigger wallpaper, more widgets, a build running) | fixed 2026-11-22: `tools/budget.sh` measures a fresh shell in a nested niri with a throwaway home (fixtures `minimal` and `realistic`); `--live` reports the live shell without failing |
| 17 | P3 | `tools/golden.sh --update` could record pictures from a stale binary | fixed 2026-11-22: `--update` rebuilds first; a comparison warns when the sources are newer than the binary |
| 18 | P2 | On battery yarro changes nothing by default (the two profile rules are empty); no visible power report | open: roadmap Phase 1 |
| 19 | P1 | Battery draw (ASUS TUF FX507VV, 2026-11-22): the CPU package is ≈ 35% of the battery draw; the keyboard backlight alone is ≈ 1.5 W (≈ 14%), the 144 Hz panel ≈ 0.6 W, powertop's platform tunables ≈ 0.5 W (each measured as paired runs, reverted afterwards); the shell's own CPU use is not a main cause (0.3% CPU, 12 wakeups/s) | open: yarro has no policy for any of them yet (roadmap Phase 1) |

### End-to-end checks (tools/e2e.sh)

Run against the real shell in a nested niri with a throwaway home (test input only with `YARRO_TEST_IPC=1`). Results of the first run: panels 7/7, shortcut tiles 9/9 (do-not-disturb flips and flips back, coffee writes its state file), layouts 10/10 after fixing the save folder, gallery 1/1, split bar 5/5, island 6/6 after fixing the closing redraw (the pill stayed at full width until it vanished). Not covered: the keyboard backlight (needs the real LED), fractional placement after a resolution change, a live colour picture of the bar on the real desktop.

## Install and uninstall proof (T3b, home folder part) — 2026-12-01
Run in a throwaway `HOME` (`env -i`, `--no-sudo`, built from source, Fedora host) inside a private PID namespace (`unshare -Urpf --mount-proc`, with
`YARRO_AS_ROOT=1` because the namespace's user looks like root), file list taken before and after. The namespace matters: the uninstaller quits the
running shell and kills the agents by name, and a first run without it took down the author's live desktop (restarted at once; a lesson for the
test, not a flaw of the installer). Both steps exit 0 and the uninstall asks for no password (`--no-sudo` is honoured now; before it ran `sudo`
for the NVIDIA profile file even then).

| Step | Files in the home folder |
|---|---|
| empty home | 5 entries |
| after `./install.sh --yes --no-sudo` | 2819 (about 2,500 of them build and font caches) |
| after `./install.sh --uninstall` | the entries below, nothing else of yarro's |

Left on purpose after the uninstall: `~/.config/yarro/shell.json` (your settings), the config snapshot in `~/.local/state/yarro/config-snapshots`,
`~/Pictures/Screenshots` (your pictures), `~/.cache/yarro/install.log` (the evidence), the `counted` marker (so a later install is not counted
twice) and a few empty parent directories. Caches of other programs (fontconfig, the package manager) are not yarro's.
Fixed by this proof: the starting `config.kdl` the installer wrote (comment only, no backup to restore) and the empty directories yarro made are
removed now, and `wallpaper.png`, `niri-off` and `missing-packages` no longer outlive the uninstall.

Not covered, needs a root shell or a VM: the login screen (`xcy-login`, removed with the `sudo` line the uninstaller prints; do not run it on a
machine whose login screen you use), system packages, a full-system image diff. A clean-VM run stays on the list of hardware sessions.

## Clean-system install and uninstall (T3b, container) — 2026-12-01
`tools/clean-install.sh` runs the installer in a fresh Fedora container (podman, an ordinary user with sudo, packages and the build from source),
lists every file of the system before, after the install and after the uninstall. Result of the run: install exit 0, uninstall exit 0.
- The uninstall leaves nothing of yarro's outside the home folder: one file under `/usr/local` (`share/applications/mimeinfo.cache`, a cache the desktop-file tools regenerate), no unit, no login screen file.
- In the home folder only `~/.config/yarro/shell.json` and one config snapshot remain (kept on purpose, see above).
- The packages the installer asked the package manager for (niri and its dependencies, the build tools) stay installed: they belong to the
  package manager, and the uninstall says so rather than removing software other programs may need.
This is a container, not a machine: a boot, the login manager and a real GPU are not part of it. A run on a virtual machine with a graphical
login stays on the list of hardware sessions (QEMU is installed on the author's machine for it).

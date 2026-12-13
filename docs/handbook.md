# Handbook

How the project is laid out and why. The reasons matter more than the rules: when a rule gets in the way, change the rule with a record in
[`adr/`](adr/README.md), do not step around it. Words used here are explained in the [glossary](GLOSSARY.md).

## Where things go

| What | Where | Why there |
|---|---|---|
| The desktop shell (bar, dock, popups, launcher, settings, lock, notifications) | `shell/src/` (one module per surface or service) | one binary, `yarrod`, also the `yarro` command line |
| The drawing library every program shares | `shell/px/` (`yarro-px`) | one look; released with its own tag `px-vX.Y.Z` |
| Background services (polkit agent, automount, screencast, notifications bridge) | `shell/agents/` (`yarro-agents`) | they run apart from the shell and must survive its restart |
| Developer tools (docs checks, i18n checks, snapshots, flake lock) | `shell/dev/` (`yarro-dev`) | not shipped to users |
| Apps (files, view, play, shot) and the login screen | [xcyOS/apps](https://github.com/xcyOS/apps) and [xcyOS/login](https://github.com/xcyOS/login), each pinning `yarro-px` from this repository | they release and break independently of the shell |
| niri configuration yarro writes | `config/niri/` (templates), the user's `~/.config/yarro/niri/` (output) | written files are generated, never edited by hand |
| syndr integration | `shell/src/syndr.rs` (IPC client, settings), `syndrwin.rs` (windows and workspaces from syndr's state), `syntab.rs` (compositor page from syndr's schema) | yarro writes only syndr's `settings.toml`, never the user's `config.toml` |
| Install, update, release, packaging | the xbps templates in [xcyOS/pkgs](https://github.com/xcyOS/pkgs), `docs/PACKAGING.md` | xbps owns installs and updates; the shell's own updater is off |
| Checks and measurements | `tools/` (`check.sh`, `golden.sh`, `budget.sh`, `e2e.sh`, `widget-audit.sh`, `lint.sh`) | one command before every commit: `tools/check.sh --fast` |
| Reference pictures | `tools/golden.txt` (hashes), made by `tools/golden.sh --update` | a visual change must be looked at before it is accepted |
| Design tokens (colour, type, shape, motion) | `docs/design/README.md` | one place to check before writing a colour or a size |
| Documents | `docs/` (EN and RU twins), `README.md`, `CHANGELOG.md` and `.ru.md` | the twins are checked to be in step |
| Plans | outside the repository (`~/yarro/plans/`); decisions that last go to `docs/adr/` | plans change daily, decisions should not |

A new surface is a module in `shell/src/`, registered in the registry, with a shot target in `shell/src/shot.rs`, a golden picture, a settings
page and a row in `docs/CONFIG.md` for every key it adds.

## Naming

- Settings keys are camelCase in `shell.json` (`gameNtsync`), snake_case fields in `config.rs`. Every key has a default and a row in
  `docs/CONFIG.md` and `docs/CONFIG.ru.md`; a test fails when one is missing (`yarro config example` is generated from the same table).
- Commands are `yarro <noun> <verb>` and read like the thing they do (`yarro update check`, `yarro doctor games`). Every command has help text.
- Shot targets are `surface:state` (`settings:games-eco`), pictures are named by them.
- Files are lower-case with underscores, one module per file; a module that grows past what one person can hold is split by responsibility.

## Errors and exit codes

Rule 1 of the project: never fail silently. An error says **what happened**, **why** when it is known, and **what to do**; an empty state has
an icon, a sentence and an action. In code, an error path ends in a sentence a person can act on (`explain_fetch`, `charge_error`, `nm_reason`
are examples), not in a raw message from a library or a program.

Exit codes of the command line: `0` done or nothing to do, `1` the work failed or a check found a problem, `2` the command was used wrongly
(help is printed). Output for people goes to stdout; machine-readable output is a flag, never the default.

## Text and languages

- Strings in the source are Russian (the source language) with English in `PAIRS`; Brazilian Portuguese is required for every string
  (`i18n_pt_br.rs`); the other languages fall back to English and are listed in `yarro-dev check-i18n`.
- Texts with values use `tf!(ru, en, pt, args…)` so the order of words can differ per language.
- A string that is intentionally Russian in a test or a data table carries `// i18n-ok`.
- Every picture is also rendered in English and in every language to check that text fits (`shot --fit`).

## Tests and the gate

`tools/check.sh --fast` builds without warnings and runs: i18n and docs checks, every panel rendered in English, text fitting, the widget audit,
the golden pictures, clippy (a ratchet: warnings may only go down), `cargo deny`, the size and idle budget, unit tests, shell syntax, the niri
configuration, and the installer dry run. `tools/e2e.sh` clicks the real shell in a nested niri. Both must be green before a commit; there is no hosted CI
(xcyOS uses no GitHub Actions minutes), so the commit is the gate.

**Pictures must not depend on the machine.** The golden run fixes the clock (`YARRO_FROZEN_NOW`), the time zone (UTC), the fonts (only the ones
in the repository), the icons (none), the programs found (none) and the system state (the mock in `shot.rs`: Wi-Fi, battery, graphs). Anything
that reads the real machine inside a picture shows up as a difference on CI; fix it at the source, never by loosening the check.

## Adding a setting

A yes/no or a whole number is one row of the schema (`shell/src/schema.rs`): the field and its default in `config.rs`, the row (label, hint,
search words, page, level, kind), and the rows in `docs/CONFIG.md` and `.ru.md`. The page shows it with `schema::toggle` or `schema::slider`,
the click needs no handler, settings search finds it, and the tests check that the row names a real setting with a default on its grid, that
the document rows exist, and that the default matches the record (`shell/data/defaults.json`: a default changes on purpose or not at all;
regenerate with `yarrod config example | grep -v '^\s*//' > shell/data/defaults.json`). The games page and the dock size are on the schema;
other pages move over one at a time with identical pictures.

## Changing things

1. Change the code and its tests. If the change is visible, `tools/golden.sh` lists the pictures; look at them, then `--update`.
2. Add a row to `docs/CONFIG.md` and `.ru.md` for a new key; add an entry to `CHANGELOG.md` and `.ru.md` under *Unreleased*.
3. `tools/check.sh --fast`, then `tools/e2e.sh` for anything with a window.
4. Commit with a message that says what changed and why. Deploy to the live desktop with `tools/deploy.sh --modules`; the previous commit is
   the rollback.

## Releases

`tools/release.sh X.Y.Z` makes the version bump, the module tags (signed with the release key), the binaries and the signed tag, then asks before
it publishes. `tools/release.sh --check X.Y.Z` lists everything that is missing without changing anything. A published tag is never moved
(see [ADR 0006](adr/0006-update-trust.md)).

## Budgets

The shell's size and idle cost are limits in `tools/budget.txt`; they change only by a recorded decision
([ADR 0001](adr/0001-binary-size-budget.md)). A feature that costs idle time is on demand, not always on.

## Ratchets

A ratchet is a number that may only go down, kept in a file next to its script: clippy warnings (`tools/lint-baseline`), colours written into
the code instead of the theme (`tools/exposure-baseline`). When you fix some, lower the number with the script's `--update`; raising it to make
a check pass is never the answer.

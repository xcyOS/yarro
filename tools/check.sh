#!/usr/bin/env bash
# One command before every commit: build without warnings, i18n (static + every panel rendered
# in English), the English and Russian docs in step, shell syntax, niri config,
# installer dry run in a throwaway HOME.
# Touches nothing outside the repo and the temp dir. Usage: tools/check.sh [--fast]
#   --fast  skip the installer dry run
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"
# проверки не пишут в настоящую папку вида экрана входа (/var/lib/xcy-login/look)
mkdir -p "$TMP/greet-look"
export XCY_LOGIN_LOOK="$TMP/greet-look"
trap 'rm -rf "$TMP"' EXIT
# the bundled fonts, straight from the checkout: every machine (CI included) measures text with the same Noto Sans
export YARRO_FONTS="$ROOT/fonts"
FAST=0
[[ ${1:-} == --fast ]] && FAST=1
fail=0
step() { printf '\e[1m── %s\e[0m\n' "$1"; }
bad() { printf '\e[31m✗ %s\e[0m\n' "$1"; fail=1; }
ok() { printf '\e[32m✓ %s\e[0m\n' "$1"; }

step "old names (renamed to yarro and syndr on 2026-12-12)"
"$ROOT/tools/check-old-names" && ok "no old names" || bad "old names (tools/check-old-names)"

step "build (release, warnings are errors)"
out="$(cargo build --release --locked --workspace --message-format short --manifest-path "$ROOT/shell/Cargo.toml" 2>&1)"
if [[ $? -ne 0 ]]; then
  printf '%s\n' "$out" | grep -E '^(error|.*: error)' | head -20
  bad "build failed"
elif grep -q 'warning:' <<<"$out"; then
  grep 'warning:' <<<"$out" | grep -v 'generated [0-9]* warning' | head -20
  bad "build has warnings"
else
  ok "build"
fi
BIN="$ROOT/shell/target/release/yarrod"

step "versions"
want="$(cat "$ROOT/VERSION")"
vbad=0
for f in "$ROOT"/shell/Cargo.toml "$ROOT"/shell/*/Cargo.toml; do
  [[ -f $f ]] || continue
  # yarro-px has its own version: the modules take it by the tag px-vX.Y.Z (see shell/px/Cargo.toml)
  [[ $f == */shell/px/Cargo.toml ]] && continue
  v="$(sed -n '0,/^version = "\(.*\)"/s//\1/p' "$f")"
  [[ $v == "$want" ]] || { echo "${f#"$ROOT"/}: $v, VERSION: $want"; vbad=1; }
done
((vbad)) && bad "crate versions differ from VERSION (tools/release.sh sets them)" || ok "every crate is $want"

step "i18n"
DEV="$ROOT/shell/target/release/yarro-dev"
"$DEV" check-i18n || bad "static i18n"
# README, CHANGELOG, docs/* and their .ru.md twins: one skeleton, links, anchors
"$DEV" check-docs && ok "docs: English and Russian in step" || bad "docs EN/RU (yarro-dev check-docs)"
if [[ -x $BIN ]]; then
  # every panel drawn offscreen in English: any Russian text left on screen fails
  "$BIN" shot --defaults --lang en -o "$TMP/en" | grep untranslated
  [[ ${PIPESTATUS[0]} -eq 0 ]] && ok "shot --lang en: no Russian left" || bad "shot --lang en"
  "$BIN" shot --defaults --lang ru -o "$TMP/ru" >/dev/null || bad "shot --lang ru (render crashed?)"
fi
# the shell in Brazilian Portuguese: nothing left in Russian or English from the catalogs
"$BIN" shot --lang pt-BR -o "$TMP/pt" --defaults | grep untranslated
[[ ${PIPESTATUS[0]} -eq 0 ]] && ok "yarrod shot --lang pt-BR" || bad "yarrod shot --lang pt-BR"
# every language (a missing line shows in English): every text fits its place, nothing cut
fit=0
for lang in ru en pt-BR es de fr uk pl ar; do
  "$BIN" shot --defaults --fit --lang "$lang" -o "$TMP/$lang" >"$TMP/fit.log" 2>&1 || { grep -E "layout:|untranslated" "$TMP/fit.log" | head -10; fit=1; }
done
((fit)) && bad "yarrod shot --fit (shorten the translation or give the text room)" || ok "yarrod shot --fit: all eight languages, every text fits"
# the services' windows (yarro-agents): both looks, three languages, nothing left untranslated
AG="$ROOT/shell/target/release/yarro-agents"
printf '{"preset":"plain"}\n' >"$TMP/plain.json"
printf '{"preset":"yarro","palette":"ash"}\n' >"$TMP/yarro.json"
ag=0
for look in plain yarro; do
  for lang in en ru pt-BR es de fr uk pl ar; do
    YARRO_STYLE="$TMP/$look.json" "$AG" shot --lang "$lang" -o "$TMP/ag-$look-$lang" >"$TMP/ag.log" 2>&1 || { tail -5 "$TMP/ag.log"; ag=1; }
  done
done
((ag)) && bad "yarro-agents shot" || ok "yarro-agents shot: plain and yarro, every language"
# widgets: every kind, framed, at every size, must fit inside its card (tools/widget-audit.sh)
if "$ROOT/tools/widget-audit.sh" >"$TMP/widgets.log" 2>&1; then ok "$(head -1 "$TMP/widgets.log")"; else cat "$TMP/widgets.log" | head -12; bad "widget cards (tools/widget-audit.sh)"; fi
# visual regression: the picture of every target that does not show the clock against tools/golden.txt
if "$ROOT/tools/golden.sh" >"$TMP/golden.log" 2>&1; then ok "$(head -1 "$TMP/golden.log")"; else cat "$TMP/golden.log" | head -14; bad "visual regression (tools/golden.sh; after looking: tools/golden.sh --update)"; fi
step "lint and budget"
tools/lint.sh && ok "clippy ratchet and cargo-deny" || bad "lint (tools/lint.sh)"
tools/exposure.sh && ok "exposure ratchet (colours written into the code)" || bad "exposure (tools/exposure.sh)"
tools/detail-audit.sh && ok "detail audit ratchet (bare empty states, hand-made matching)" || bad "detail audit (tools/detail-audit.sh)"
# the idle measurement is taken in a nested session right after builds and pictures; on a busy machine a single reading can be off
# (seen 2026-12-09: 20 MB and 100 % cpu once, then three clean runs of the same build). One retry after a pause; a real regression fails both.
if tools/budget.sh 8; then ok "size and idle budget"; else
  echo "budget: measuring once more after a pause (a busy machine can distort one reading)"
  sleep 45
  tools/budget.sh 8 && ok "size and idle budget (second reading)" || bad "budget (tools/budget.sh)"
fi

step "unit tests"
"$ROOT/tools/test.sh" >"$TMP/test.log" 2>&1 && ok "cargo test" || { tail -20 "$TMP/test.log"; bad "cargo test"; }
# a package manager's build (Nix, distro packages): the updater is off (docs/PACKAGING.md)
"$ROOT/tools/test.sh" --release --locked -p yarrod --features package-managed --quiet package_manager_owns_updates >"$TMP/managed.log" 2>&1 && ok "cargo test (package-managed)" || { tail -20 "$TMP/managed.log"; bad "cargo test --features package-managed"; }

step "scripts"
for f in "$ROOT"/tools/*.sh; do
  bash -n "$f" || bad "syntax: ${f#"$ROOT"/}"
done
if command -v shellcheck >/dev/null; then
  shellcheck -S error -x "$ROOT"/tools/*.sh || bad "shellcheck"
fi
ok "scripts parsed"

# checks of a local checkout that are not part of the repository
if [[ -x $ROOT/tools/check.local.sh ]]; then
  step "local"
  "$ROOT/tools/check.local.sh" || bad "tools/check.local.sh"
fi

step "niri config"
if command -v niri >/dev/null; then
  # what a new home gets: the starting config.kdl with yarro's part (base, binds, rules) through one
  # include, and a config of one's own with the include line added at its top
  h="$TMP/niri-home"
  box=(env -u DBUS_SESSION_BUS_ADDRESS -u NIRI_CONFIG HOME="$h" XDG_CONFIG_HOME= XDG_STATE_HOME= XDG_CACHE_HOME= XDG_DATA_HOME= XDG_RUNTIME_DIR="$h" NIRI_SOCKET= WAYLAND_DISPLAY=)
  mkdir -p "$h"
  if "${box[@]}" "$BIN" niri connect >/dev/null && "${box[@]}" "$BIN" niri write && "${box[@]}" niri validate -c "$h/.config/niri/config.kdl" >/dev/null 2>&1; then
    ok "the starting config with yarro's part validates"
  else
    bad "niri validate: the starting config"
  fi
  printf '// mine\ninput {\n}\nbinds {\n    Mod+Space { spawn "true"; }\n}\n' >"$h/.config/niri/config.kdl"
  if "${box[@]}" "$BIN" niri connect >/dev/null && grep -q "yarro/niri/yarro.kdl" "$h/.config/niri/config.kdl" && "${box[@]}" niri validate -c "$h/.config/niri/config.kdl" >/dev/null 2>&1; then
    ok "a config of one's own with yarro's line validates"
  else
    bad "niri validate: a config of one's own with yarro's line"
  fi
else
  echo "niri not installed, skipped"
fi

# xcyOS: no installer here (xbps and `xcy install` install yarro), so no installer dry run.


echo
if ((fail)); then
  printf '\e[31mcheck: FAILED\e[0m\n'
  exit 1
fi
printf '\e[32mcheck: all good\e[0m\n'

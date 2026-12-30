#!/usr/bin/env bash
# Exportiert die Demo-Insel und prüft sie in Godot 4 ohne Fenster.
# Aufruf: GODOT=/pfad/zu/godot tests/godot/run.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
godot="${GODOT:-godot}"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
cargo run -q -p blockora-export --example demo_island -- "$work/out" | tee "$work/log"
mkdir "$work/p"
cp "$work"/out/insel_godot/{insel.glb,blockora_zones.gd} tests/godot/check.gd "$work/p"
grep SOLL "$work/log" > "$work/p/soll.txt"
grep EIS "$work/log" > "$work/p/eis.txt"
printf 'config_version=5\n[application]\nconfig/name="Pruefung"\n' > "$work/p/project.godot"
timeout 300 "$godot" --headless --path "$work/p" --import 2>&1 | grep -iE 'error|warn' || true
timeout 120 "$godot" --headless --path "$work/p" --script check.gd

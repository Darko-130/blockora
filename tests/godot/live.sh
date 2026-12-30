#!/usr/bin/env bash
# Prüft das Godot-Plugin und die Live-Verbindung im echten Editor, ohne Fenster.
# Aufruf: GODOT=/pfad/zu/godot tests/godot/live.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
cargo build -q --release -p blockora-export --example live
mkdir "$work/addons"
cp -r godot/addons/blockora tests/godot/live_probe "$work/addons"
cat > "$work/project.godot" <<'P'
config_version=5
[application]
config/name="Live"
[editor_plugins]
enabled=PackedStringArray("res://addons/blockora/plugin.cfg", "res://addons/live_probe/plugin.cfg")
P
LIVE="$PWD/target/release/examples/live" timeout 110 "${GODOT:-godot}" --headless --editor --path "$work" > "$work/log" 2>&1 || true
grep -E '^(OK|FEHLER|ERGEBNIS)|ERROR|WARNING' "$work/log"
grep -q '^ERGEBNIS: 0 Fehler' "$work/log"

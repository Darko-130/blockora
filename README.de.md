# Blockora

[English](README.md) | **Deutsch**

Desktop-App für Linux, um 3D-Welten schnell als Graybox (Blockout) zu bauen und in
Godot 4, Unity und Unreal Engine 5 weiterzuverwenden. 1 Einheit = 1 Meter.

![Editor mit Insel, Berg, See, Lava, Loch und Brücke](docs/editor.png)

## Funktionen

- **Terrain:** Pinsel, Rampen, acht Landschaftsformen, echte Löcher, Zufallswelten
- **Flüsse, Seen, Teiche und Meere**, die Bett, Ufer und Strand selbst graben ([Anleitung](docs/water.md#deutsch))
- **Flächen und Objekte:** Wasser, Lava, Sumpf, Eis und sieben Graybox-Objekte
- **Gruppen:** mehrere Elemente zusammen verschieben, drehen, skalieren und kopieren
- **Eigene Bausteine:** ein Haus oder einen Turm einmal speichern und in jedem Projekt einsetzen
- **Spielmarker:** Startpunkt, Gegner, Ziel und Auslösezonen, im Export als benannte Knoten
- **Wege:** Linie anklicken, das Terrain passt sich an
- **Messen:** Abstand, Steigung und ob ein Sprung zu schaffen ist
- **Heightmaps** importieren (PNG, TIFF/GeoTIFF, RAW), etwa von echten Landschaften
- **Live in Godot:** Änderungen erscheinen von selbst in offenen Godot-Szenen ([Anleitung](docs/godot-plugin.md#deutsch))
- **KI-Agenten:** Claude Code und andere können über MCP in der offenen Welt bauen ([Anleitung](docs/mcp.md#deutsch))
- **Testmodus** in Ego-Sicht, Rückgängig für alles, Autosave

## Starten

Das AppImage gibt es unter [Releases](../../releases).

```sh
chmod +x Blockora-x86_64.AppImage
./Blockora-x86_64.AppImage
```

Für 64-Bit-ARM (Raspberry Pi 5, ARM-Laptops) gibt es `Blockora-aarch64.AppImage`, bisher nur in einer Emulation getestet.

Nötig ist nur ein Vulkan-Grafiktreiber. Ohne FUSE:
`./Blockora-x86_64.AppImage --appimage-extract-and-run`.

## In 5 Minuten zur Insel

1. **Insel** wählen (Umschalt + 7) und in die Mitte klicken. Das Meer entsteht gleich mit.
2. **Berg** (Umschalt + 1) auf die Insel klicken.
3. **Tal** (Umschalt + 3): Länge und Breite verkleinern, dann klicken und in die Talrichtung ziehen.
4. **Wasser** (Alt + 1): rechts **See** wählen und ins Tal klicken. Dann **Fluss** wählen, Punkte vom Berg bis zum See anklicken und Enter drücken.
5. **Lava** (Alt + 2): **Teich** wählen und an eine andere Stelle klicken.
6. **Loch** (7) in den Hang schneiden.
7. **Testen** (F5) und durch die Welt laufen, Esc beendet.
8. **Exportieren** (Strg + E), Godot 4 wählen, GLB in den Projektordner legen.

Alle Tastenkürzel stehen in [SHORTCUTS.md](SHORTCUTS.md). F1 zeigt sie in der App.

![Testmodus in Ego-Sicht](docs/test-mode.png)

## Export

| | GLB | Heightmap | Lochmaske |
|---|---|---|---|
| Godot 4 | Terrain, Eis und Objekte mit `-col`, Flüssigkeiten ohne | nicht nötig | PNG, 1 px = 1 m |
| Unity | ohne `-col` | RAW, 16 Bit, 2ⁿ+1 | PNG, Terrain-Holes-Auflösung |
| Unreal 5 | ohne `-col` | PNG, 16 Bit, z. B. 1009 oder 2017 | PNG, Landscape-Auflösung |

Gruppen werden zu Elternknoten (`Group_01`), Marker zu leeren Knoten wie `Enemy_01` mit ihrem Tag. Sie stehen
auch in der exportierten `*_info.json`. Für Godot macht `blockora_zones.gd` aus Auslösern echte `Area3D`-Zonen.

Jeder Export enthält eine `IMPORT.md` mit den konkreten Zahlen für die jeweilige Engine.

Der Godot-Export ist in Godot 4.7.1 geprüft. Die Exporte für Unity und Unreal sind dort noch nicht getestet.

## Dateien

- Projekte: `*.blockora`, werden atomar gespeichert (0.2 öffnet Dateien aus 0.1, umgekehrt nicht)
- Bausteine: `~/.local/share/blockora/prefabs/`
- Einstellungen: `~/.config/blockora/settings.json`
- Autosave: `~/.local/share/blockora/autosave/`, wird nach einem Absturz beim Start angeboten

## Entwickeln

| Crate | Inhalt |
|---|---|
| `crates/core` | Terrain, Pinsel, Landschaftsformen, Wege, Objekte, Flächen, Marker, Bausteine, Generator, Undo, Projektdatei |
| `crates/export` | GLB, Heightmaps (Export und Import), Masken, Live-Verbindung zu Godot |
| `crates/app` | Bevy-Ansicht, egui-Oberfläche, Testmodus mit Rapier, MCP-Server |
| `godot/addons/blockora` | das Godot-Plugin |

`core` und `export` hängen nicht von Bevy ab.

```sh
cargo run --release -p blockora                  # starten
cargo test --workspace                           # Tests
GODOT=/pfad/zu/godot tests/godot/live.sh         # das Godot-Plugin prüfen
cargo lint                                       # clippy, Warnungen sind Fehler
GODOT=/pfad/zu/godot tests/godot/run.sh          # Export im echten Godot prüfen
packaging/build-appimage.sh                      # AppImage nach dist/, mit `aarch64` für ARM
```

Zum Bauen braucht es unter Debian/Ubuntu `libwayland-dev libxkbcommon-dev pkg-config`.

## Lizenzen

Schrift Inter: SIL Open Font License 1.1 (`crates/app/assets/fonts`). Die Lizenztexte aller
eingebauten Rust-Bibliotheken liegen im AppImage unter `usr/share/licenses` (erzeugt von
`packaging/licenses.py`).

# Blockora

**English** | [Deutsch](README.de.md)

Build 3D blockout (graybox) worlds in minutes and take them to Godot 4, Unity and
Unreal Engine 5. Blockora is a standalone Linux desktop app written in Rust. It is about
shape, scale and playability, not finished graphics. 1 unit = 1 metre.

![Editor with an island, mountain, lake, lava, hole and bridge](docs/editor.png)

## Features

- **Terrain:** raise, lower, smooth, flatten, ramp and noise brushes
- **Landforms in one click:** mountain, hill, valley, canyon, crater, plateau, island, riverbed
- **Real holes** in the terrain, in the collision too
- **Rivers, lakes, ponds and seas** that dig their own bed, banks and beaches ([guide](docs/water.md))
- **Surfaces:** water, lava, swamp and ice, each with its own behaviour in test mode
- **Graybox objects:** cube, ramp, stairs, cylinder, wall, arch, bridge, with grid snapping
- **Groups:** select several elements, move, rotate, scale and copy them together
- **Your own prefabs:** save a house or tower once and place it in every project
- **Gameplay markers:** start point, enemies, goal and trigger zones, exported as named nodes
- **Roads:** click a line and the terrain adapts to it
- **Measuring:** distance, slope and whether a jump is possible
- **Random worlds** from a seed, or real landscapes from a **heightmap** (PNG, TIFF/GeoTIFF, RAW)
- **Live in Godot:** changes appear in your open Godot scenes by themselves ([guide](docs/godot-plugin.md))
- **AI agents:** Claude Code and others can build in the open world over MCP ([guide](docs/mcp.md))
- **Test mode:** walk through your world as a 1.80 m tall character
- **Undo for everything**, autosave and recovery after a crash
- Interface in English and German

![River from a mountain through a lake into the sea](docs/water.png)

## Download

Get the AppImage from [Releases](../../releases):

| File | For |
|---|---|
| `Blockora-x86_64.AppImage` | PCs and laptops with Intel or AMD processors |
| `Blockora-aarch64.AppImage` | 64-bit ARM, such as Raspberry Pi 5 or ARM laptops (so far only tested in emulation) |

```sh
chmod +x Blockora-x86_64.AppImage
./Blockora-x86_64.AppImage
```

You only need a Vulkan graphics driver. It runs on X11 and Wayland. Without FUSE, add
`--appimage-extract-and-run`.

## An island in 5 minutes

1. Pick **Island** (Shift + 7) and click in the middle. The sea is added for you.
2. Click a **Mountain** (Shift + 1) onto the island.
3. **Valley** (Shift + 3): reduce length and width, then click and drag in its direction.
4. **Water** (Alt + 1): choose **Lake** on the right and click into the valley. Then choose **River**, click points from the mountain to the lake and press Enter.
5. **Lava** (Alt + 2): choose **Pond** and click somewhere else.
6. Cut a **Hole** (7) into the slope.
7. Press **Test** (F5) and walk around. Esc returns to the editor.
8. **Export** (Ctrl + E), choose Godot 4 and put the GLB into your project folder.

All shortcuts are listed in [SHORTCUTS.md](SHORTCUTS.md). F1 shows them in the app.

![Test mode in first person](docs/test-mode.png)

## Export

| | GLB | Heightmap | Hole mask |
|---|---|---|---|
| Godot 4 | terrain, ice and objects with `-col`, liquids without | not needed | PNG, 1 px = 1 m |
| Unity | without `-col` | RAW, 16-bit, 2ⁿ+1 | PNG, terrain holes resolution |
| Unreal 5 | without `-col` | PNG, 16-bit, e.g. 1009 or 2017 | PNG, landscape resolution |

Groups become parent nodes (`Group_01`). Markers become empty nodes such as `Enemy_01` with their tag,
and are also listed in the exported `*_info.json`. For Godot, `blockora_zones.gd` turns triggers into
`Area3D` zones.

Every export comes with an `IMPORT.md` that lists the exact values for the engine.

The Godot export is checked in Godot 4.7.1 for scale, heights, collision, holes, groups, markers
and trigger zones. The Unity and
Unreal exports have not been tested in those engines yet. Feedback is welcome.

## Files

- Projects: `*.blockora` (0.2 opens files from 0.1, but not the other way round)
- Prefabs: `~/.local/share/blockora/prefabs/`
- Settings: `~/.config/blockora/settings.json`
- Autosave: `~/.local/share/blockora/autosave/`

## Building from source

You need stable Rust. On Debian and Ubuntu, also install `libwayland-dev libxkbcommon-dev pkg-config`.

```sh
cargo run --release -p blockora                  # run
cargo test --workspace                           # tests
GODOT=/path/to/godot tests/godot/live.sh         # check the Godot plugin
cargo lint                                       # clippy, warnings are errors
GODOT=/path/to/godot tests/godot/run.sh          # check the export in Godot
packaging/build-appimage.sh                      # AppImage in dist/, add `aarch64` for ARM
```

| Crate | Contents |
|---|---|
| `crates/core` | terrain, brushes, landforms, roads, objects, surfaces, markers, prefabs, generator, undo, project files |
| `crates/export` | GLB, heightmaps (export and import), masks, live connection to Godot |
| `crates/app` | Bevy view, egui interface, test mode with Rapier, MCP server |
| `godot/addons/blockora` | the Godot plugin |

`core` and `export` do not depend on Bevy.

## Licences

The Inter font is under the SIL Open Font License 1.1 (`crates/app/assets/fonts`). The licence
texts of all bundled Rust libraries are in the AppImage under `usr/share/licenses`.

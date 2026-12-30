# Blockora 0.2.0

Build faster: work with several elements at once, reuse your own prefabs and mark up gameplay.

## New

- **Multi-selection and groups:** drag a frame or Shift + click, then move, rotate, scale, copy or group (Ctrl + G)
- **Your own prefabs:** save a selection and place it again in any project
- **Gameplay markers:** start point, enemy, goal and trigger zone. Test mode begins at the start point and shows
  triggers and goals
- **Roads:** click a line, the terrain adapts and slopes are evened out
- **Measuring:** distance, slope and whether the test character can make the jump
- Exports contain groups as parent nodes and markers as named nodes with tags. The Godot export includes a script
  that turns triggers into `Area3D` zones

## Good to know

- Projects from 0.1 open as usual. Projects saved with 0.2 cannot be opened in 0.1.
- Roads only shape the terrain. On flat ground they are not visible.
- The ARM version has only been tested in emulation.
- The Unity and Unreal exports have not been tested in those engines yet.

## Which file?

- **`Blockora-x86_64.AppImage`** for PCs and laptops with Intel or AMD processors
- **`Blockora-aarch64.AppImage`** for 64-bit ARM, such as Raspberry Pi 5

```sh
chmod +x Blockora-x86_64.AppImage
./Blockora-x86_64.AppImage
```

# Blockora 0.1.0

First release. Build 3D blockout worlds on Linux and export them to Godot 4, Unity and Unreal Engine 5.

## Which file?

- **`Blockora-x86_64.AppImage`** for PCs and laptops with Intel or AMD processors
- **`Blockora-aarch64.AppImage`** for 64-bit ARM, such as Raspberry Pi 5

Make it executable and start it. You only need a Vulkan graphics driver:

```sh
chmod +x Blockora-x86_64.AppImage
./Blockora-x86_64.AppImage
```

## What it can do

- Terrain brushes, eight landforms, real holes and a random world generator
- Water, lava, swamp and ice, plus seven graybox objects with grid snapping
- Test mode in first person, undo for everything, autosave
- Export as GLB, 16-bit heightmap and hole mask, each with an import guide

## Known limits

- The ARM version has only been tested in emulation.
- The Unity and Unreal exports have not been tested in those engines yet.

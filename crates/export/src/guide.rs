//! Kurze Importanleitungen mit den konkreten Zahlen des Exports.

use crate::heightmap::Heightmap;
use crate::{Engine, ExportOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}

pub fn text(
    opt: &ExportOptions,
    name: &str,
    cells: usize,
    map: Option<&Heightmap>,
    terrain_mesh: bool,
    markers: bool,
) -> String {
    let de = opt.language == Language::German;
    let mut text = match (opt.engine, map) {
        (Engine::Unity, Some(m)) => unity(de, name, cells, m, terrain_mesh),
        (Engine::Unreal, Some(m)) => unreal(de, name, m, terrain_mesh),
        _ => godot(de, name),
    };
    if markers {
        text += &marker_text(de, opt.engine, name);
    }
    text
}

fn marker_text(de: bool, engine: Engine, n: &str) -> String {
    let mut s = if de {
        format!(
            "\n## Spielmarker\n\n\
Startpunkte, Gegner, Ziele und Auslöser sind leere Knoten mit den Namen `Start_01`,\n`Enemy_01`, `Goal_01` und `Trigger_01`. Sie liegen unter `Markers` oder in ihrer Gruppe\nunter `Groups`. Position und Drehung sind gesetzt, die Blickrichtung ist die lokale\n-Z-Achse der GLB. `{n}_info.json` enthält alle Marker zusätzlich als Liste mit Tag,\nPosition und Größe.\n"
        )
    } else {
        format!(
            "\n## Gameplay markers\n\n\
Start points, enemies, goals and triggers are empty nodes named `Start_01`, `Enemy_01`,\n`Goal_01` and `Trigger_01`. They are below `Markers`, or in their group below `Groups`.\nPosition and rotation are set, the facing direction is the local -Z axis of the GLB.\n`{n}_info.json` also lists all markers with tag, position and size.\n"
        )
    };
    if engine == Engine::Godot {
        s += if de {
            "\nBeispiel: `player.global_transform = $Welt.find_child(\"Start_01\").global_transform`\n\n\
Auslöser werden mit `blockora_zones.gd` zu echten Zonen: das Skript an den eingefügten\nWelt-Knoten hängen und das Signal `zone_entered(tag, body)` verbinden.\n"
        } else {
            "\nExample: `player.global_transform = $World.find_child(\"Start_01\").global_transform`\n\n\
`blockora_zones.gd` turns triggers into real zones: attach the script to the world node in\nyour scene and connect the signal `zone_entered(tag, body)`.\n"
        };
    }
    s
}

/// Liegt dem Godot-Export bei, sobald es Auslöser gibt.
pub const ZONES_SCRIPT: &str = r#"extends Node3D
## Turns the trigger markers of a Blockora export into Area3D zones.
## Attach this script to the instanced world and connect the signals.

signal zone_entered(tag: String, body: Node3D)
signal zone_exited(tag: String, body: Node3D)


func _ready() -> void:
	for marker: Node3D in find_children("Trigger_*", "Node3D", true, false):
		var info: Dictionary = marker.get_meta("extras", {})
		# With the Blockora plugin the zones exist already.
		if not info.has("size") or marker.has_node("Zone"):
			continue
		var tag: String = info.get("tag", "")
		var size := Vector3(info["size"][0], info["size"][1], info["size"][2])
		var shape := CollisionShape3D.new()
		shape.shape = BoxShape3D.new()
		shape.shape.size = size
		shape.position.y = size.y / 2.0
		var area := Area3D.new()
		area.add_child(shape)
		# The ground and other static bodies are always inside, so they do not count.
		area.body_entered.connect(func(body: Node3D) -> void:
			if not body is StaticBody3D: zone_entered.emit(tag, body))
		area.body_exited.connect(func(body: Node3D) -> void:
			if not body is StaticBody3D: zone_exited.emit(tag, body))
		marker.add_child(area)
"#;

fn godot(de: bool, n: &str) -> String {
    if de {
        format!(
            "# {n}: Import in Godot 4\n\n\
1. `{n}.glb` in den Projektordner kopieren. Godot importiert die Datei automatisch.\n\
2. Die Datei aus dem Dateisystem-Dock in eine 3D-Szene ziehen. Fertig.\n\n\
## Was passiert beim Import?\n\n\
- Maßstab und Achsen stimmen ohne Einstellungen: 1 Einheit = 1 m, Y zeigt nach oben.\n\
- Terrain, Eis und Objekte tragen die Endung `-col`. Godot erzeugt daraus je einen\n  `StaticBody3D` mit passender Kollision und entfernt die Endung aus dem Namen.\n\
- Löcher sind echte Öffnungen, sichtbar und in der Kollision.\n\
- Wasser, Lava und Sumpf haben absichtlich keine Kollision.\n\
- Der Typ-Tag steht in den Metadaten der Knoten: `node.get_meta(\"extras\")[\"tag\"]`.\n\n\
## Schadenszone für Lava\n\n\
Unter dem Lava-Knoten eine `Area3D` mit `CollisionShape3D` anlegen und das Signal\n`body_entered` verbinden.\n\n\
`{n}_holes.png` ist die Lochmaske von oben (weiß = Loch, 1 Pixel = 1 m, links = -X,\noben = -Z). Für den normalen Import wird sie nicht gebraucht.\n"
        )
    } else {
        format!(
            "# {n}: importing into Godot 4\n\n\
1. Copy `{n}.glb` into your project folder. Godot imports it automatically.\n\
2. Drag the file from the FileSystem dock into a 3D scene. Done.\n\n\
## What happens on import?\n\n\
- Scale and axes are correct without any settings: 1 unit = 1 m, Y is up.\n\
- Terrain, ice and objects end in `-col`. Godot turns each into a `StaticBody3D` with\n  matching collision and removes the suffix from the name.\n\
- Holes are real openings, both visible and in the collision.\n\
- Water, lava and swamp have no collision on purpose.\n\
- The type tag is in the node metadata: `node.get_meta(\"extras\")[\"tag\"]`.\n\n\
## Damage zone for lava\n\n\
Add an `Area3D` with a `CollisionShape3D` below the lava node and connect the\n`body_entered` signal.\n\n\
`{n}_holes.png` is the hole mask seen from above (white = hole, 1 pixel = 1 m, left = -X,\ntop = -Z). The normal import does not need it.\n"
        )
    }
}

fn unity(de: bool, n: &str, cells: usize, m: &Heightmap, mesh: bool) -> String {
    let (r, lo) = (m.resolution, m.height_at_0_m);
    let h = m.height_at_65535_m - m.height_at_0_m;
    let p = -(cells as f32) / 2.0;
    let script = UNITY_SCRIPT.replace("NAME", n);
    if de {
        let hint = if mesh {
            "\nDie GLB enthält das Terrain auch als Mesh. Beim Einsatz des Unity-Terrains den Knoten\n`Terrain` in der GLB-Instanz deaktivieren, sonst liegt der Boden doppelt.\n"
        } else {
            ""
        };
        format!(
            "# {n}: Import in Unity\n\n\
## Objekte und Flächen (GLB)\n\n\
1. Im Package Manager `com.unity.cloud.gltfast` installieren.\n\
2. `{n}.glb` nach `Assets` kopieren und bei (0, 0, 0) in die Szene ziehen.\n   glTFast rechnet die Achsen selbst um. 1 Einheit = 1 m.\n\
3. Kollision: die Meshes unter `Objects`, `Groups` und `Ice` auswählen und `Mesh Collider`\n   hinzufügen. Wasser, Lava und Sumpf ohne Collider lassen.\n{hint}\n\
## Terrain (Heightmap)\n\n\
1. GameObject > 3D Object > Terrain anlegen, Position ({p}, {lo}, {p}).\n\
2. Terrain-Einstellungen > Import Raw: `{n}_heightmap.raw`\n\n\
| Einstellung | Wert |\n|---|---|\n| Depth | Bit 16 |\n| Resolution | {r} |\n| Byte Order | Windows |\n| Flip Vertically | aus |\n| Terrain Size X / Y / Z | {cells} / {h} / {cells} |\n\n\
## Löcher\n\n\
Heightmaps kennen keine Löcher. `{n}_holes.png` enthält sie als Maske (weiß = Loch).\n\
In Unity mit `Paint Holes` nachzeichnen oder dieses Skript nach `Assets/Editor` legen,\ndas Terrain auswählen und Tools > Blockora > Apply Holes aufrufen. In den\nImporteinstellungen der Maske vorher `Read/Write` einschalten, `Non-Power of 2` auf `None`\nund `Max Size` auf mindestens {r} stellen.\n\n```csharp\n{script}```\n"
        )
    } else {
        let hint = if mesh {
            "\nThe GLB also contains the terrain as a mesh. If you use the Unity terrain, disable the\n`Terrain` node in the GLB instance, otherwise the ground exists twice.\n"
        } else {
            ""
        };
        format!(
            "# {n}: importing into Unity\n\n\
## Objects and surfaces (GLB)\n\n\
1. Install `com.unity.cloud.gltfast` in the Package Manager.\n\
2. Copy `{n}.glb` to `Assets` and drag it into the scene at (0, 0, 0).\n   glTFast converts the axes. 1 unit = 1 m.\n\
3. Collision: select the meshes below `Objects`, `Groups` and `Ice` and add a\n   `Mesh Collider`. Leave water, lava and swamp without colliders.\n{hint}\n\
## Terrain (heightmap)\n\n\
1. Create GameObject > 3D Object > Terrain at position ({p}, {lo}, {p}).\n\
2. Terrain settings > Import Raw: `{n}_heightmap.raw`\n\n\
| Setting | Value |\n|---|---|\n| Depth | Bit 16 |\n| Resolution | {r} |\n| Byte Order | Windows |\n| Flip Vertically | off |\n| Terrain Size X / Y / Z | {cells} / {h} / {cells} |\n\n\
## Holes\n\n\
Heightmaps cannot store holes. `{n}_holes.png` contains them as a mask (white = hole).\n\
Redraw them with `Paint Holes`, or put this script into `Assets/Editor`, select the\nterrain and run Tools > Blockora > Apply Holes. Before that, enable `Read/Write` in the\nmask's import settings, set `Non-Power of 2` to `None` and `Max Size` to at least {r}.\n\n```csharp\n{script}```\n"
        )
    }
}

const UNITY_SCRIPT: &str = r#"using UnityEditor;
using UnityEngine;

public static class BlockoraHoles
{
    [MenuItem("Tools/Blockora/Apply Holes")]
    static void Apply()
    {
        var terrain = Selection.activeGameObject?.GetComponent<Terrain>();
        var guids = AssetDatabase.FindAssets("NAME_holes t:Texture2D");
        if (terrain == null || guids.Length == 0) { Debug.LogError("Select the terrain; mask NAME_holes.png must be in Assets."); return; }
        var mask = AssetDatabase.LoadAssetAtPath<Texture2D>(AssetDatabase.GUIDToAssetPath(guids[0]));
        int n = terrain.terrainData.holesResolution;
        if (mask.width != n) { Debug.LogError($"Mask is {mask.width} px, terrain needs {n} px."); return; }
        var pixels = mask.GetPixels32();
        var solid = new bool[n, n];
        // Texture rows start at the bottom, the mask starts at the lowest Z.
        for (int z = 0; z < n; z++)
            for (int x = 0; x < n; x++)
                solid[z, x] = pixels[(n - 1 - z) * n + x].r < 128;
        Undo.RegisterCompleteObjectUndo(terrain.terrainData, "Apply Holes");
        terrain.terrainData.SetHoles(0, 0, solid);
    }
}
"#;

fn unreal(de: bool, n: &str, m: &Heightmap, mesh: bool) -> String {
    let r = m.resolution;
    let [xy, z] = m.unreal_scale.unwrap_or([100.0, 100.0]);
    if de {
        let hint = if mesh {
            "\nDie GLB enthält das Terrain auch als Mesh. Beim Einsatz der Landscape die Meshes\n`Terrain_*` nicht platzieren, sonst liegt der Boden doppelt.\n"
        } else {
            ""
        };
        format!(
            "# {n}: Import in Unreal Engine 5\n\n\
## Objekte und Flächen (GLB)\n\n\
1. Datei > Import Into Level, `{n}.glb` wählen, Position (0, 0, 0).\n   Der Importer rechnet Meter in Zentimeter und die Achsen auf Z oben um. Maßstab bei 1 lassen.\n\
2. Kollision: die importierten Static Meshes (außer Water, Lava, Swamp) markieren,\n   Asset Actions > Bulk Edit via Property Matrix, `Collision Complexity` auf\n   `Use Complex Collision As Simple`.\n\
3. Bei Water, Lava und Swamp in der Szene `Collision Presets` auf `NoCollision` stellen.\n{hint}\n\
## Landscape (Heightmap)\n\n\
1. Landscape-Modus > Manage > New > Import from File: `{n}_heightmap.png` ({r} x {r}).\n\
2. Werte eintragen:\n\n\
| Einstellung | Wert |\n|---|---|\n| Location | 0 / 0 / 0 |\n| Scale X / Y | {xy:.4} |\n| Scale Z | {z} |\n\n\
Damit liegt die Landscape deckungsgleich zur GLB.\n\n\
## Löcher\n\n\
Heightmaps kennen keine Löcher. `{n}_holes.png` hat die Auflösung der Heightmap\n(weiß = Loch, oben links = -X/-Y). Die Landscape braucht dafür ein Material mit\n`Landscape Visibility Mask`. Danach die Maske im Landscape-Modus für den Layer\n`Visibility` importieren oder die Löcher mit dem Visibility-Werkzeug nachzeichnen.\n"
        )
    } else {
        let hint = if mesh {
            "\nThe GLB also contains the terrain as a mesh. If you use the landscape, do not place the\n`Terrain_*` meshes, otherwise the ground exists twice.\n"
        } else {
            ""
        };
        format!(
            "# {n}: importing into Unreal Engine 5\n\n\
## Objects and surfaces (GLB)\n\n\
1. File > Import Into Level, choose `{n}.glb`, location (0, 0, 0).\n   The importer converts metres to centimetres and the axes to Z up. Keep scale 1.\n\
2. Collision: select the imported static meshes (except Water, Lava, Swamp),\n   Asset Actions > Bulk Edit via Property Matrix, set `Collision Complexity` to\n   `Use Complex Collision As Simple`.\n\
3. For Water, Lava and Swamp set `Collision Presets` to `NoCollision` in the level.\n{hint}\n\
## Landscape (heightmap)\n\n\
1. Landscape mode > Manage > New > Import from File: `{n}_heightmap.png` ({r} x {r}).\n\
2. Enter these values:\n\n\
| Setting | Value |\n|---|---|\n| Location | 0 / 0 / 0 |\n| Scale X / Y | {xy:.4} |\n| Scale Z | {z} |\n\n\
The landscape then lines up with the GLB.\n\n\
## Holes\n\n\
Heightmaps cannot store holes. `{n}_holes.png` has the heightmap's resolution\n(white = hole, top left = -X/-Y). The landscape needs a material with a\n`Landscape Visibility Mask`. Then import the mask for the `Visibility` layer in landscape\nmode, or redraw the holes with the visibility tool.\n"
        )
    }
}

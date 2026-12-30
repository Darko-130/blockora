# Godot plugin / Godot-Plugin

**English** | [Deutsch](#deutsch)

With the plugin, changes in Blockora appear in your open Godot scenes by themselves.

1. In Blockora: **File > Connect to Godot**, choose the folder with your `project.godot`, then **Connect**.
   Blockora copies the plugin into the project and writes the world.
2. In Godot: **Project > Project Settings > Plugins**, switch on **Blockora**.
3. Drag `res://blockora/<name>.tscn` into your level.

From now on, build in Blockora. The first import of a large world takes a while. After that only the changed parts
are imported, which usually takes a few seconds.

- Add your own nodes to your level, not to the scenes in `res://blockora`. Those are overwritten.
- Trigger markers get an `Area3D` named `Zone`. Connect its `body_entered` signal.
- The connection ends when you open another world or close Blockora. Everything in the Godot project stays.
- Without the plugin, Godot picks up the changes as soon as its window gets the focus.

---

## Deutsch

Mit dem Plugin erscheinen Änderungen aus Blockora von selbst in deinen offenen Godot-Szenen.

1. In Blockora: **Datei > Mit Godot verbinden**, den Ordner mit deiner `project.godot` wählen, dann **Verbinden**.
   Blockora kopiert das Plugin ins Projekt und schreibt die Welt.
2. In Godot: unter **Projekt > Projekteinstellungen > Plugins** **Blockora** einschalten.
3. `res://blockora/<Name>.tscn` in dein Level ziehen.

Ab jetzt baust du in Blockora. Der erste Import einer großen Welt dauert etwas. Danach werden nur die geänderten
Teile importiert, das dauert meist wenige Sekunden.

- Eigene Knoten in deinem Level anlegen, nicht in den Szenen unter `res://blockora`. Die werden überschrieben.
- Auslöser bekommen eine `Area3D` namens `Zone`. Verbinde deren Signal `body_entered`.
- Die Verbindung endet, wenn du eine andere Welt öffnest oder Blockora schließt. Im Godot-Projekt bleibt alles erhalten.
- Ohne Plugin übernimmt Godot die Änderungen, sobald sein Fenster den Fokus bekommt.

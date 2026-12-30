@tool
# Läuft im echten Godot-Editor und prüft, ob offene Szenen Änderungen aus
# Blockora ohne Zutun übernehmen.
extends EditorPlugin

var fails := 0

func check(ok: bool, what: String) -> void:
	print(("OK    " if ok else "FEHLER ") + what)
	if not ok: fails += 1

func _enter_tree() -> void:
	run.call_deferred()

func write(step: int) -> void:
	OS.execute(OS.get_environment("LIVE"), [ProjectSettings.globalize_path("res://"), str(step)])

func find(what: String) -> Node:
	var root := EditorInterface.get_edited_scene_root()
	return root.find_child(what, true, false) if root else null

func wait_for(test: Callable, seconds: float) -> int:
	var start := Time.get_ticks_msec()
	while not test.call():
		if Time.get_ticks_msec() - start > seconds * 1000: return -1
		await get_tree().create_timer(0.05).timeout
	return Time.get_ticks_msec() - start

func height(x: float, z: float) -> float:
	var node := find("Terrain_03_04") as MeshInstance3D
	if node == null: return NAN
	for v in node.mesh.get_faces():
		# Godot speichert die Punkte komprimiert, also nicht ganz genau.
		if absf(v.x - x) < 0.1 and absf(v.z - z) < 0.1: return v.y
	return NAN

func run() -> void:
	var fs := EditorInterface.get_resource_filesystem()
	await get_tree().create_timer(1.0).timeout
	write(0)
	var ready := func() -> bool: return not fs.is_scanning() and ResourceLoader.exists("res://blockora/insel/terrain_07_07.glb") and fs.get_file_type("res://blockora/insel.tscn") != ""
	var ms := await wait_for(ready, 60)
	check(ms >= 0, "Erster Import: %d ms" % ms)
	var root := Node3D.new(); root.name = "Level"
	var world: Node = load("res://blockora/insel.tscn").instantiate(PackedScene.GEN_EDIT_STATE_INSTANCE)
	root.add_child(world); world.owner = root
	var own := Node3D.new(); own.name = "Eigenes"
	world.add_child(own); own.owner = root
	var packed := PackedScene.new(); packed.pack(root)
	ResourceSaver.save(packed, "res://level.tscn"); root.free()
	EditorInterface.open_scene_from_path("res://level.tscn")
	await get_tree().create_timer(1.0).timeout
	check(find("Zone") is Area3D, "Auslöser ist eine Zone")
	check(absf(height(-64, 64)) < 0.1, "Vorher ist der Boden flach: %s" % height(-64, 64))
	write(1)
	ms = await wait_for(func() -> bool: return height(-64, 64) > 3.0, 15)
	check(ms >= 0, "Hügel ist in der offenen Szene: %d ms" % ms)
	await get_tree().create_timer(1.0).timeout
	write(2)
	ms = await wait_for(func() -> bool: var c := find("Cube_01"); return c != null and is_equal_approx(c.global_position.y, 7.0), 15)
	check(ms >= 0, "Würfel ist verschoben: %d ms" % ms)
	check(find("Eigenes") != null and find("Zone") is Area3D, "Eigene Knoten bleiben erhalten")
	print("ERGEBNIS: %d Fehler" % fails)
	get_tree().quit(1 if fails else 0)

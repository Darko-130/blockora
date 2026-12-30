# Prüft einen Blockora-Export in Godot: Maßstab, Kollision, Löcher, Tags.
extends SceneTree

var fails := 0
func check(ok: bool, what: String) -> void:
	print(("OK    " if ok else "FEHLER ") + what)
	if not ok: fails += 1

func ray(space: PhysicsDirectSpaceState3D, a: Vector3, b: Vector3) -> Dictionary:
	return space.intersect_ray(PhysicsRayQueryParameters3D.create(a, b))

func _initialize() -> void:
	var scene: Node3D = load("res://insel.glb").instantiate()
	var zones := []
	scene.set_script(load("res://blockora_zones.gd"))
	scene.zone_entered.connect(func(tag: String, body: Node3D) -> void: zones.append([tag, body]))
	root.add_child(scene)
	await physics_frame
	await physics_frame
	var space := scene.get_world_3d().direct_space_state
	var box := AABB()
	for n in scene.find_children("Terrain_*", "MeshInstance3D", true, false):
		box = box.merge(n.global_transform * n.get_aabb())
	check(is_equal_approx(box.size.x, 1024) and is_equal_approx(box.size.z, 1024), "Terrain 1024 x 1024 m: %s" % box.size)
	for line in FileAccess.get_file_as_string("res://soll.txt").strip_edges().split("\n"):
		var p := line.split(" ")
		var x := float(p[1]); var z := float(p[2]); var y := float(p[3])
		var h := ray(space, Vector3(x, 190, z), Vector3(x, -100, z))
		check(not h.is_empty() and absf(h.position.y - y) < 0.02, "Bodenhöhe (%s, %s) soll %.3f ist %s" % [x, z, y, h.get("position")])
	check(ray(space, Vector3(0, 190, 100), Vector3(0, -100, 100)).is_empty(), "Loch ist in der Kollision offen")
	check(not ray(space, Vector3(8, 190, 100), Vector3(8, -100, 100)).is_empty(), "Boden neben dem Loch trägt")
	for k in ["Cube", "Ramp", "Stairs", "Cylinder", "Wall", "Arch", "Bridge"]:
		var n: Node = scene.find_child(k + "_01", true, false)
		check(n != null and n.find_children("*", "StaticBody3D", true, false).size() == 1, k + " hat Kollision")
	var top := ray(space, Vector3(-75, 210, 0), Vector3(-75, 195, 0))
	check(not top.is_empty() and absf(top.position.y - 202.0) < 0.001, "Würfel ist 2 m hoch")
	check(scene.find_child("Ice_01", true, false).find_children("*", "StaticBody3D", true, false).size() == 1, "Eis trägt")
	var frozen := FileAccess.get_file_as_string("res://eis.txt").strip_edges().split(" ")
	var ice := ray(space, Vector3(float(frozen[1]), 190, float(frozen[2])), Vector3(float(frozen[1]), -100, float(frozen[2])))
	check(not ice.is_empty() and absf(ice.position.y - float(frozen[3])) < 0.02, "Zugefrorener See trägt auf %s m: %s" % [frozen[3], ice.get("position")])
	var river: MeshInstance3D = scene.find_child("Water_03", true, false)
	check(river != null and river.get_meta("extras").get("shape") == "river", "Fluss ist als Fluss markiert")
	var arrays := river.mesh.surface_get_arrays(0)
	var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var uvs: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV]
	var first := 0
	var last := 0
	for i in uvs.size():
		if uvs[i].y < uvs[first].y: first = i
		if uvs[i].y > uvs[last].y: last = i
	check(uvs[last].y - uvs[first].y > 100 and points[first].y > points[last].y + 1, "Fluss fällt entlang V: %.1f m auf %.0f m" % [points[first].y - points[last].y, uvs[last].y - uvs[first].y])
	for k in ["Water_01", "Water_02", "Water_03", "Lava_01"]:
		var n: Node = scene.find_child(k, true, false)
		check(n != null and n.find_children("*", "CollisionObject3D", true, false).is_empty(), k + " ohne Kollision")
	var lava := scene.find_child("Lava_01", true, false)
	check(lava.has_meta("extras") and lava.get_meta("extras")["tag"] == "lava", "Lava trägt Tag: %s" % str(lava.get_meta_list()))
	var enemy: Node3D = scene.find_child("Enemy_01", true, false)
	check(enemy.get_parent() == scene.find_child("Group_01", true, false) and scene.find_child("Cube_01", true, false).get_parent() == enemy.get_parent(), "Gruppe enthält Würfel und Gegner")
	check(enemy.global_position.distance_to(Vector3(-60, 200, 5)) < 0.001 and (-enemy.global_basis.z).distance_to(Vector3.LEFT) < 0.001, "Gegner steht richtig und schaut nach -X")
	check(enemy.get_meta("extras")["tag"] == "enemy" and scene.find_child("Start_01", true, false).get_class() == "Node3D", "Marker sind Knoten mit Tag")
	# Echte 1,80-m-Figur fallen lassen.
	var body := CharacterBody3D.new()
	var shape := CollisionShape3D.new()
	shape.shape = CapsuleShape3D.new(); shape.shape.height = 1.8; shape.shape.radius = 0.3
	shape.position.y = 0.9
	body.add_child(shape); root.add_child(body)
	body.global_position = Vector3(0, 40, 0)
	for i in 400:
		await physics_frame
		body.velocity.y -= 9.81 / 60.0
		body.move_and_slide()
		if body.is_on_floor(): break
	check(body.is_on_floor(), "Figur landet auf dem Boden bei y = %.2f" % body.global_position.y)
	check(zones.size() == 1 and zones[0] == ["dorfplatz", body], "Auslöser meldet die Figur: %s" % str(zones))
	print("ERGEBNIS: %d Fehler" % fails)
	quit(1 if fails else 0)

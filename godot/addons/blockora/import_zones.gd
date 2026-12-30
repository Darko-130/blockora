@tool
extends EditorScenePostImportPlugin
## Gives every trigger marker of a Blockora world an Area3D named "Zone".
## Connect its body_entered signal in your scene or from a script.


func _post_process(scene: Node) -> void:
	for marker in scene.find_children("Trigger_*", "Node3D", true, false):
		var info: Dictionary = marker.get_meta("extras", {})
		if info.get("type") != "trigger" or not info.has("size"):
			continue
		var size := Vector3(info["size"][0], info["size"][1], info["size"][2])
		var shape := CollisionShape3D.new()
		shape.name = "Shape"
		shape.shape = BoxShape3D.new()
		shape.shape.size = size
		shape.position.y = size.y / 2.0
		var zone := Area3D.new()
		zone.name = "Zone"
		zone.set_meta("tag", info.get("tag", ""))
		marker.add_child(zone)
		zone.owner = scene
		zone.add_child(shape)
		shape.owner = scene

@tool
extends EditorPlugin
## Watches the worlds Blockora writes to res://blockora and imports them again
## as soon as they change. Godot then refreshes them in all open scenes.

const FOLDER := "res://blockora"

var _zones := preload("import_zones.gd").new()
var _timer := Timer.new()
var _seen := {}
var _last := {}


func _enter_tree() -> void:
	add_scene_post_import_plugin(_zones)
	# Everything that is already there gets imported by Godot on startup.
	_seen = _worlds()
	_timer.wait_time = 0.25
	_timer.timeout.connect(_check)
	add_child(_timer)
	_timer.start()


func _exit_tree() -> void:
	remove_scene_post_import_plugin(_zones)
	_timer.queue_free()


func _worlds() -> Dictionary:
	var found := {}
	if not DirAccess.dir_exists_absolute(FOLDER):
		return found
	for file in DirAccess.get_files_at(FOLDER):
		if file.get_extension() == "tscn":
			_note(FOLDER.path_join(file), found)
			var parts := FOLDER.path_join(file.get_basename())
			if DirAccess.dir_exists_absolute(parts):
				for part in DirAccess.get_files_at(parts):
					if part.get_extension() == "glb":
						_note(parts.path_join(part), found)
	return found


func _note(path: String, found: Dictionary) -> void:
	found[path] = FileAccess.get_modified_time(path)


func _check() -> void:
	var files := EditorInterface.get_resource_filesystem()
	if files.is_scanning():
		return
	var now := _worlds()
	# Wait until Blockora has finished writing.
	var settled := now == _last
	_last = now
	if now == _seen or not settled:
		return
	var changed := PackedStringArray()
	var scan := now.size() < _seen.size()
	for path: String in now:
		if now[path] == _seen.get(path):
			continue
		if path.get_extension() == "glb" and FileAccess.file_exists(path + ".import"):
			changed.append(path)
		else:
			scan = true
	_seen = now
	if not changed.is_empty():
		files.reimport_files(changed)
	if scan:
		files.scan()

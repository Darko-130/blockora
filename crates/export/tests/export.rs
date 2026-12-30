//! Prüft die geschriebenen Dateien mit einem unabhängigen glTF-Leser.
#![allow(clippy::unwrap_used)]

use blockora_core::*;
use blockora_export::*;
use glam::{Quat, Vec2, Vec3};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn world() -> World {
    let mut w = World::new(256, 0.0);
    // Unsymmetrisch: Berg bei +X, Loch bei -X/-Z. So fallen Spiegelungen auf.
    let mut f = Landform::preset(LandformKind::Hill);
    f.height = 40.0;
    f.apply(&mut w.terrain, Vec2::new(70.0, 0.0));
    for z in 40..50 {
        for x in 20..30 {
            w.terrain.set_hole(x, z, true);
        }
    }
    for (i, k) in SurfaceKind::ALL.into_iter().enumerate() {
        let s = Surface::new(k, Vec3::new(i as f32 * 20.0 - 60.0, 1.0, 60.0), Vec2::new(10.0, 6.0));
        w.surfaces.insert(i as u32, s);
    }
    for (i, k) in ObjectKind::ALL.into_iter().enumerate() {
        let mut o = GrayObject::new(k, Vec3::new(i as f32 * 12.0 - 40.0, 0.0, -80.0));
        o.rotation = Quat::from_rotation_y(0.5);
        o.group = if i < 2 { 7 } else { 0 };
        w.objects.insert(100 + i as u32, o);
    }
    for (i, k) in MarkerKind::ALL.into_iter().enumerate() {
        let mut m = Marker::new(k, Vec3::new(i as f32 * 5.0, 2.0, 30.0));
        m.yaw = 90.0;
        m.group = if k == MarkerKind::Enemy { 7 } else { 0 };
        w.markers.insert(200 + i as u32, m);
    }
    w
}

fn run(engine: Engine, res: usize) -> (PathBuf, ExportReport) {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    let n = RUNS.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("blockora-export-{}-{n}", std::process::id()));
    let opt = ExportOptions {
        engine,
        directory: dir.clone(),
        name: "Test Welt".into(),
        terrain_mesh: true,
        heightmap_resolution: res,
        language: Language::German,
    };
    let r = export(&world(), &opt, &|p| assert!((0.0..=1.0).contains(&p))).unwrap();
    for f in &r.files {
        assert!(r.folder.join(f).is_file());
    }
    (dir, r)
}

type Triangles = Vec<[Vec3; 3]>;

fn load(r: &ExportReport) -> BTreeMap<String, Triangles> {
    let bytes = fs::read(r.folder.join("Test_Welt.glb")).unwrap();
    // `from_slice` prüft zugleich die Regeln der glTF-Spezifikation.
    let g = gltf::Gltf::from_slice(&bytes).unwrap();
    let bin = g.blob.clone().unwrap();
    let mut out = BTreeMap::new();
    // Gruppen verschieben ihre Mitglieder.
    let shift: BTreeMap<usize, Vec3> = g
        .nodes()
        .flat_map(|p| p.children().map(move |c| (c.index(), Vec3::from_array(p.transform().decomposed().0))))
        .collect();
    for n in g.nodes().filter(|n| n.mesh().is_some()) {
        let (t, q, s) = n.transform().decomposed();
        assert_eq!(s, [1.0; 3]);
        let (t, q) = (Vec3::from_array(t) + shift[&n.index()], Quat::from_array(q));
        let p = n.mesh().unwrap().primitives().next().unwrap();
        let rd = p.reader(|_| Some(&bin));
        let v: Vec<Vec3> = rd.read_positions().unwrap().map(|p| q * Vec3::from_array(p) + t).collect();
        assert_eq!(rd.read_normals().unwrap().count(), v.len());
        let i: Vec<u32> = rd.read_indices().unwrap().into_u32().collect();
        let tris = i.chunks(3).map(|c| [v[c[0] as usize], v[c[1] as usize], v[c[2] as usize]]).collect();
        assert!(out.insert(n.name().unwrap().to_owned(), tris).is_none(), "Name doppelt");
        assert!(n.extras().is_some());
    }
    out
}

#[test]
fn groups_and_markers() {
    let (dir, r) = run(Engine::Godot, 0);
    let g = gltf::Gltf::from_slice(&fs::read(r.folder.join("Test_Welt.glb")).unwrap()).unwrap();
    let find = |n: &str| g.nodes().find(|x| x.name() == Some(n)).unwrap();
    let names: Vec<_> = find("Group_01").children().map(|c| c.name().unwrap().to_owned()).collect();
    assert_eq!(names, ["Cube_01-col", "Ramp_01-col", "Enemy_01"]);
    assert_eq!(find("Markers").children().count(), 3);
    // Position in der Welt trotz Gruppe unverändert.
    let at = |n: &str| Vec3::from_array(find(n).transform().decomposed().0);
    assert!((at("Group_01") + at("Enemy_01") - Vec3::new(5.0, 2.0, 30.0)).length() < 1e-4);
    assert!((at("Group_01") + at("Cube_01-col") - Vec3::new(-40.0, 0.0, -80.0)).length() < 1e-4);
    let extras: serde_json::Value = serde_json::from_str(find("Trigger_01").extras().as_ref().unwrap().get()).unwrap();
    assert_eq!(extras["size"], serde_json::json!([4.0, 3.0, 4.0]));
    assert!(r.files.contains(&"blockora_zones.gd".to_owned()));
    let info: serde_json::Value =
        serde_json::from_slice(&fs::read(r.folder.join("Test_Welt_info.json")).unwrap()).unwrap();
    assert_eq!(info["markers"].as_array().unwrap().len(), 4);
    assert_eq!(info["markers"][1]["position"], serde_json::json!([5.0, 2.0, 30.0]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn godot_names_scale_and_holes() {
    let (dir, r) = run(Engine::Godot, 0);
    let nodes = load(&r);
    for name in nodes.keys() {
        let liquid = ["Water", "Lava", "Swamp"].iter().any(|k| name.starts_with(k));
        assert_eq!(name.ends_with("-col"), !liquid, "{name}");
    }
    for n in ["Terrain_00_00-col", "Water_01", "Lava_01", "Swamp_01", "Ice_01-col", "Stairs_01-col", "Bridge_01-col"] {
        assert!(nodes.contains_key(n), "{n} fehlt");
    }
    let terrain: Vec<_> = nodes.iter().filter(|(k, _)| k.starts_with("Terrain")).flat_map(|(_, v)| v).collect();
    assert_eq!(terrain.len(), (256 * 256 - 100) * 2);
    let max = terrain.iter().flat_map(|t| t.iter()).fold(Vec3::MIN, |a, b| a.max(*b));
    assert_eq!((max.x, max.z), (128.0, 128.0));
    // Kein Dreieck über dem Loch (Zellen 20..30 / 40..50, also ab -108 / -88).
    let inside = |t: &&&[Vec3; 3]| {
        let c = (t[0] + t[1] + t[2]) / 3.0;
        (-108.0..-98.0).contains(&c.x) && (-88.0..-78.0).contains(&c.z)
    };
    assert_eq!(terrain.iter().filter(inside).count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unity_raw_matches_mirrored_mesh() {
    let (dir, r) = run(Engine::Unity, 257);
    assert!(load(&r).keys().all(|k| !k.contains("-col")));
    let raw = fs::read(r.folder.join("Test_Welt_heightmap.raw")).unwrap();
    assert_eq!(raw.len(), 257 * 257 * 2);
    let w = world();
    let m = heightmap::unity(&w.terrain, 257);
    for (row, col) in [(128usize, 58usize), (128, 198), (0, 0), (90, 40)] {
        let i = (row * 257 + col) * 2;
        let h = m.decode(u16::from_le_bytes([raw[i], raw[i + 1]]));
        // Unity-Welt: x = col - 128, glTFast setzt x_unity = -x_gltf.
        let expected = w.terrain.sample(-(col as f32 - 128.0), row as f32 - 128.0);
        assert!((h - expected).abs() < 0.01, "{h} {expected}");
    }
    let mask = image::open(r.folder.join("Test_Welt_holes.png")).unwrap().into_luma8();
    assert_eq!(mask.width(), 256);
    assert_eq!(mask.get_pixel(255 - 25, 45).0[0], 255);
    assert_eq!(mask.pixels().filter(|p| p.0[0] == 255).count(), 100);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unreal_png_reconstructs_heights() {
    let (dir, r) = run(Engine::Unreal, 253);
    let img = image::open(r.folder.join("Test_Welt_heightmap.png")).unwrap();
    assert_eq!(img.color(), image::ColorType::L16);
    let img = img.into_luma16();
    let w = world();
    let [xy, z] = heightmap::unreal(&w.terrain, 253).unreal_scale.unwrap();
    for (col, row) in [(195u32, 126u32), (60, 126), (0, 0), (252, 252)] {
        let cm = (img.get_pixel(col, row).0[0] as f32 - 32768.0) / 128.0 * z;
        let (x, y) = ((col as f32 - 126.0) * xy / 100.0, (row as f32 - 126.0) * xy / 100.0);
        assert!((cm / 100.0 - w.terrain.sample(x, y)).abs() < 0.01);
    }
    let mask = image::open(r.folder.join("Test_Welt_holes.png")).unwrap().into_luma8();
    assert_eq!(mask.width(), 253);
    assert!(mask.pixels().any(|p| p.0[0] == 255));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unreal_scale_grows_with_high_mountains() {
    let mut t = Terrain::new(256, 0.0);
    t.set_height(100, 100, 900.0);
    let m = heightmap::unreal(&t, 253);
    assert!(m.height_at_65535_m >= 900.0 && m.unreal_scale.unwrap()[1] > 100.0);
}

#[test]
fn resolutions_fit_engines() {
    for cells in [256, 512, 1024, 2048] {
        for r in Engine::Unity.heightmap_resolutions(cells) {
            assert!((r - 1).is_power_of_two());
        }
        for r in Engine::Unreal.heightmap_resolutions(cells) {
            assert!([253, 505, 1009, 2017, 4033].contains(&r));
        }
    }
    assert_eq!(Engine::Unreal.heightmap_resolutions(1024), [1009, 2017]);
}

#[test]
fn bad_input_is_an_error() {
    let mut opt = ExportOptions {
        engine: Engine::Unity,
        directory: "/proc/geht-nicht".into(),
        name: " // ".into(),
        terrain_mesh: false,
        heightmap_resolution: 257,
        language: Language::English,
    };
    assert!(matches!(export(&world(), &opt, &|_| ()), Err(ExportError::Name)));
    opt.name = "ok".into();
    assert!(matches!(export(&world(), &opt, &|_| ()), Err(ExportError::Io(..))));
    opt.directory = std::env::temp_dir();
    opt.heightmap_resolution = 1000;
    let dir = std::env::temp_dir().join("ok_unity");
    assert!(matches!(export(&world(), &opt, &|_| ()), Err(ExportError::Resolution(1000))));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn live_sync_writes_only_changes() {
    let dir = std::env::temp_dir().join(format!("blockora-live-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    assert!(live::install_plugin(&dir).is_err(), "ohne project.godot");
    fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
    live::install_plugin(&dir).unwrap();
    assert!(dir.join("addons/blockora/plugin.cfg").is_file() && !live::plugin_enabled(&dir));
    let version = format!("version=\"{}\"", env!("CARGO_PKG_VERSION"));
    assert!(fs::read_to_string(dir.join("addons/blockora/plugin.cfg")).unwrap().contains(&version));

    let mut w = world();
    let sync = |w: &World| live::sync(w, &dir, "Test Welt", &|_| {}).unwrap();
    assert_eq!(sync(&w), 4 + 1 + 1, "vier Kacheln, Elemente, Szene");
    assert_eq!(sync(&w), 0);
    w.terrain.set_height(200, 200, 9.0);
    assert_eq!(sync(&w), 1);
    w.objects.clear();
    assert_eq!(sync(&w), 1);
    let scene = fs::read_to_string(live::scene_path(&dir, "Test Welt")).unwrap();
    assert_eq!(scene.matches("instance=ExtResource").count(), 5);
    // Kacheln einer früheren, größeren Welt verschwinden, fremde Dateien bleiben.
    let folder = dir.join("blockora/Test_Welt");
    fs::write(folder.join("terrain_05_05.glb"), "alt").unwrap();
    fs::write(folder.join("terrain_notiz.txt"), "meins").unwrap();
    sync(&w);
    assert!(!folder.join("terrain_05_05.glb").exists() && folder.join("terrain_notiz.txt").exists());
}

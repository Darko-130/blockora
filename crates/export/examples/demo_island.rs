//! Exportiert die Demo-Insel (Berg, Tal, See, Lavafeld, Loch, alle Objekte)
//! für alle drei Engines: `cargo run -p blockora-export --example demo_island -- ZIEL`
use blockora_core::*;
use blockora_export::{Engine, ExportOptions, Language, export};
use glam::{Quat, Vec2, Vec3};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args().nth(1).ok_or("Zielordner fehlt")?;
    let mut w = World::new(1024, 0.0);
    let t = &mut w.terrain;
    let form = |k, t: &mut Terrain, x, z| Landform::preset(k).apply(t, Vec2::new(x, z));
    form(LandformKind::Island, t, 0.0, 0.0);
    form(LandformKind::Mountain, t, 120.0, -60.0);
    let mut valley = Landform::preset(LandformKind::Valley);
    (valley.radius, valley.width, valley.height) = (70.0, 70.0, 14.0);
    valley.apply(t, Vec2::new(-90.0, 0.0));
    let hole = Brush { kind: BrushKind::CutHole, radius: 6.0, strength: 1.0, softness: 0.0, target: 0.0, seed: 0 };
    hole.stroke(t, Vec2::new(0.0, 100.0), Vec2::new(0.0, 100.0), 0.0);
    // Fluss vom Berg ins Meer und ein zugefrorener See, beide samt Bett.
    let river = River::default();
    w.surfaces.insert(1, Surface::new(SurfaceKind::Water, Vec3::ZERO, Vec2::splat(1024.0)));
    let line = river.line(&w, &[Vec2::new(170.0, 0.0), Vec2::new(220.0, 80.0), Vec2::new(330.0, 100.0)]);
    river.apply(&mut w.terrain, &line);
    w.surfaces.extend(river.surface(SurfaceKind::Water, &line).map(|s| (40, s)));
    let frozen = Lake { variation: 0.0, ..Lake::large() };
    let middle = Vec2::new(-60.0, 160.0);
    w.surfaces.extend(frozen.surface(&w.terrain, SurfaceKind::Ice, middle).map(|s| (41, s)));
    println!("EIS {} {} {}", middle.x, middle.y, frozen.level(&w.terrain, middle));
    frozen.apply(&mut w.terrain, middle);
    let land = w.terrain.clone();
    let ground = |x: f32, z: f32| land.sample(x, z);
    let at = |x: f32, z: f32, up: f32| Vec3::new(x, ground(x, z) + up, z);
    let mut sea = Surface::new(SurfaceKind::Water, Vec3::ZERO, Vec2::splat(1024.0));
    sea.shape = SurfaceShape::Rect;
    let lake = Surface::new(SurfaceKind::Water, at(-90.0, 0.0, 4.0), Vec2::new(60.0, 90.0));
    let lava = Surface::new(SurfaceKind::Lava, at(60.0, 90.0, 0.5), Vec2::splat(40.0));
    let ice = Surface::new(SurfaceKind::Ice, Vec3::new(0.0, 60.0, -200.0), Vec2::splat(20.0));
    for (i, s) in [sea, lake, lava, ice].into_iter().enumerate() {
        w.surfaces.insert(i as u32 + 1, s);
    }
    for (i, k) in ObjectKind::ALL.into_iter().enumerate() {
        // Hoch über dem Boden, damit Prüfstrahlen nur das Objekt treffen.
        let mut o = GrayObject::new(k, Vec3::new(i as f32 * 25.0 - 75.0, 200.0, 0.0));
        o.rotation = Quat::from_rotation_y(0.0);
        // Würfel und Rampe bilden mit einem Gegner eine Gruppe.
        o.group = if i < 2 { 50 } else { 0 };
        w.objects.insert(i as u32 + 10, o);
    }
    let mut enemy = Marker::new(MarkerKind::Enemy, Vec3::new(-60.0, 200.0, 5.0));
    (enemy.group, enemy.yaw) = (50, 90.0);
    let mut trigger = Marker::new(MarkerKind::Trigger, Vec3::new(0.0, w.terrain.sample(0.0, 0.0), 0.0));
    trigger.tag = "dorfplatz".into();
    let start = Marker::new(MarkerKind::Start, Vec3::new(20.0, w.terrain.sample(20.0, 5.0), 5.0));
    for (i, m) in [enemy, trigger, start].into_iter().enumerate() {
        w.markers.insert(i as u32 + 30, m);
    }
    for engine in Engine::ALL {
        let opt = ExportOptions {
            engine,
            directory: dir.clone().into(),
            name: "insel".into(),
            terrain_mesh: true,
            heightmap_resolution: engine.heightmap_resolutions(1024).first().copied().unwrap_or(0),
            language: Language::German,
        };
        let r = export(&w, &opt, &|_| ())?;
        println!("{} {:?} {} Dreiecke", r.folder.display(), r.files, r.triangles);
    }
    // Sollhöhen für die Prüfung in Godot.
    for (x, z) in [(0.0, 0.0), (120.0, -60.0), (-90.0, 0.0), (300.0, 300.0), (33.3, -71.9)] {
        println!("SOLL {x} {z} {}", ground(x, z));
    }
    Ok(())
}

//! Prüfhilfe für die Live-Verbindung: `live PROJEKT [Schritt]`
//! Schritt 0 legt eine Welt an, 1 verändert Terrain, 2 verschiebt einen Würfel.
use blockora_core::*;
use blockora_export::live;
use glam::{Vec2, Vec3};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let project = std::path::PathBuf::from(args.next().ok_or("Projektordner fehlt")?);
    let step: u32 = args.next().unwrap_or_default().parse().unwrap_or(0);
    let mut w = World::new(1024, 0.0);
    Landform::preset(LandformKind::Mountain).apply(&mut w.terrain, Vec2::new(200.0, 0.0));
    if step >= 1 {
        let mut hill = Landform::preset(LandformKind::Hill);
        hill.radius = 20.0;
        hill.apply(&mut w.terrain, Vec2::new(-64.0, 64.0));
    }
    let up = if step >= 2 { 7.0 } else { 0.0 };
    w.objects.insert(1, GrayObject::new(ObjectKind::Cube, Vec3::new(5.0, up, 5.0)));
    w.markers.insert(2, Marker::new(MarkerKind::Trigger, Vec3::ZERO));
    live::install_plugin(&project)?;
    let t = std::time::Instant::now();
    println!("{} Dateien in {} ms", live::sync(&w, &project, "insel", &|_| {})?, t.elapsed().as_millis());
    Ok(())
}

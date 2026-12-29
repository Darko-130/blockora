//! 16-Bit-Heightmaps und Lochmasken.
//!
//! Achsen (intern = glTF: X rechts, Y oben, Z zum Betrachter):
//! - Unity: glTFast spiegelt X. Spalte i der RAW liegt bei Unity-X, also wird
//!   die Zeile gespiegelt gelesen. Zeile 0 ist das kleinste Z.
//! - Unreal: X = glTF-X, Y = glTF-Z, Z = glTF-Y. Bildspalten laufen entlang X,
//!   Bildzeilen entlang Y, also ohne Spiegelung.

use crate::ExportError;
use blockora_core::Terrain;
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Heightmap {
    pub resolution: usize,
    #[serde(skip)]
    pub values: Vec<u16>,
    /// Höhe in Metern bei Wert 0 bzw. 65535.
    pub height_at_0_m: f32,
    pub height_at_65535_m: f32,
    /// Unreal-Skalierung (X = Y, Z) in cm je Quad bzw. in Landscape-Einheiten.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreal_scale: Option<[f32; 2]>,
}

impl Heightmap {
    /// Höhe in Metern, die die Engine aus einem Wert rekonstruiert.
    pub fn decode(&self, v: u16) -> f32 {
        self.height_at_0_m + (self.height_at_65535_m - self.height_at_0_m) * v as f32 / 65535.0
    }

    pub fn raw_le(&self) -> Vec<u8> {
        self.values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    pub fn png16(&self) -> Result<Vec<u8>, ExportError> {
        let r = self.resolution as u32;
        let bytes: Vec<u8> = self.values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let mut out = Vec::new();
        PngEncoder::new(&mut out).write_image(&bytes, r, r, ExtendedColorType::L16)?;
        Ok(out)
    }
}

pub fn png8(values: &[u8], size: usize) -> Result<Vec<u8>, ExportError> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out).write_image(values, size as u32, size as u32, ExtendedColorType::L8)?;
    Ok(out)
}

/// Tastet das Terrain mit `res` × `res` Punkten über die volle Weltgröße ab.
fn resample(t: &Terrain, res: usize, mirror_x: bool, f: impl Fn(f32) -> u16) -> Vec<u16> {
    let step = t.cells() as f32 / (res - 1) as f32;
    let mut out = Vec::with_capacity(res * res);
    for row in 0..res {
        for col in 0..res {
            let c = if mirror_x { res - 1 - col } else { col };
            out.push(f(t.sample(c as f32 * step - t.half(), row as f32 * step - t.half())));
        }
    }
    out
}

pub fn unity(t: &Terrain, res: usize) -> Heightmap {
    let (lo, hi) = t.height_range();
    // Ganze Meter, damit sich die Werte in Unity leicht eintippen lassen.
    let lo = lo.floor();
    let hi = hi.ceil().max(lo + 1.0);
    let values = resample(t, res, true, |h| ((h - lo) / (hi - lo) * 65535.0).round() as u16);
    Heightmap { resolution: res, values, height_at_0_m: lo, height_at_65535_m: hi, unreal_scale: None }
}

pub fn unreal(t: &Terrain, res: usize) -> Heightmap {
    let (lo, hi) = t.height_range();
    // Unreal: Höhe[cm] = (Wert - 32768) / 128 * Z-Skalierung.
    // Skalierung 100 deckt ±256 m ab, mehr gibt es nur bei Bedarf.
    let scale_z = (lo.abs().max(hi.abs()) / 255.9 * 100.0).max(100.0).ceil();
    let per_meter = 100.0 * 128.0 / scale_z;
    let values = resample(t, res, false, |h| (32768.0 + h * per_meter).round() as u16);
    let xy = t.cells() as f32 * 100.0 / (res - 1) as f32;
    Heightmap {
        resolution: res,
        values,
        height_at_0_m: -32768.0 / per_meter,
        height_at_65535_m: 32767.0 / per_meter,
        unreal_scale: Some([xy, scale_z]),
    }
}

/// Lochmaske je Zelle: weiß = Loch.
pub fn cell_mask(t: &Terrain, res: usize, mirror_x: bool) -> Vec<u8> {
    let step = t.cells() as f32 / res as f32;
    mask(res, |x, z| {
        let x = if mirror_x { res - 1 - x } else { x };
        let at = |v: usize| (v as f32 + 0.5) * step - t.half();
        t.hole_at(at(x), at(z))
    })
}

/// Lochmaske je Eckpunkt (Unreal-Layer haben die Auflösung der Heightmap).
/// Ein Punkt gilt als Loch, wenn alle angrenzenden Zellen offen sind oder er
/// mitten in einem Loch liegt; so wird die Öffnung nie zu groß.
pub fn vertex_mask(t: &Terrain, res: usize) -> Vec<u8> {
    let step = t.cells() as f32 / (res - 1) as f32;
    let e = 0.25;
    mask(res, |x, z| {
        let (wx, wz) = (x as f32 * step - t.half(), z as f32 * step - t.half());
        [(-e, -e), (e, -e), (-e, e), (e, e)].iter().all(|(dx, dz)| t.hole_at(wx + dx, wz + dz))
    })
}

fn mask(res: usize, f: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(res * res);
    for z in 0..res {
        for x in 0..res {
            out.push(if f(x, z) { 255 } else { 0 });
        }
    }
    out
}

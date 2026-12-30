//! Liest Heightmaps: PNG (8 und 16 Bit), TIFF und GeoTIFF, RAW (16 Bit, quadratisch).

use blockora_core::Terrain;
use blockora_core::terrain::{MAX_HEIGHT, MIN_HEIGHT};
use rayon::prelude::*;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;
use tiff::decoder::{Decoder, DecodingResult, Limits};

pub const EXTENSIONS: [&str; 6] = ["png", "tif", "tiff", "raw", "r16", "r8"];
/// Größte Kantenlänge. Mehr braucht keine Welt, und der Speicher bleibt begrenzt.
const MAX_SIDE: usize = 16384;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("not a readable heightmap: {0}")]
    Format(String),
    #[error("the RAW file is not square")]
    NotSquare,
    #[error("the image is too small or larger than {MAX_SIDE} pixels")]
    Size,
}

/// Eingelesene Höhen, zeilenweise von oben links.
#[derive(Clone, Debug)]
pub struct Source {
    pub width: usize,
    pub height: usize,
    values: Vec<f32>,
    /// Kleinster und größter Wert der Datei.
    pub range: (f32, f32),
    /// Die Werte sind echte Höhen in Metern, wie in Geodaten üblich.
    pub metres: bool,
    /// Nur 256 Stufen: Ohne Glätten entstehen sichtbare Terrassen.
    pub coarse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub cells: usize,
    /// Höhe des dunkelsten und hellsten Werts in Metern.
    pub low: f32,
    pub high: f32,
    /// Ganzes Bild auf das Quadrat ziehen statt die Mitte auszuschneiden.
    pub stretch: bool,
    /// Radius der Glättung in Metern.
    pub smooth: f32,
}

pub fn read(path: &Path) -> Result<Source, ImportError> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "tif" | "tiff" => read_tiff(path),
        "raw" | "r16" | "r8" => {
            let limit = (MAX_SIDE * MAX_SIDE * 2) as u64;
            if path.metadata()?.len() > limit {
                return Err(ImportError::Size);
            }
            raw(&std::fs::read(path)?, ext == "r8")
        }
        _ => read_image(path),
    }
}

fn read_image(path: &Path) -> Result<Source, ImportError> {
    let bad = |e: image::ImageError| match e {
        image::ImageError::IoError(e) if e.kind() != io::ErrorKind::UnexpectedEof => ImportError::Io(e),
        e => ImportError::Format(e.to_string()),
    };
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE as u32);
    limits.max_image_height = Some(MAX_SIDE as u32);
    limits.max_alloc = Some(2 << 30);
    reader.limits(limits);
    let img = reader.decode().map_err(bad)?;
    let coarse = img.color().bytes_per_pixel() == img.color().channel_count();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let values = img.into_luma16().into_raw().into_iter().map(f32::from).collect();
    Source::new(w, h, values, false, coarse)
}

fn raw(bytes: &[u8], eight_bit: bool) -> Result<Source, ImportError> {
    let values: Vec<f32> = if eight_bit {
        bytes.iter().map(|b| f32::from(*b)).collect()
    } else {
        if !bytes.len().is_multiple_of(2) {
            return Err(ImportError::NotSquare);
        }
        bytes.as_chunks().0.iter().map(|b| f32::from(u16::from_le_bytes(*b))).collect()
    };
    let side = values.len().isqrt();
    if side * side != values.len() {
        return Err(ImportError::NotSquare);
    }
    Source::new(side, side, values, false, eight_bit)
}

fn read_tiff(path: &Path) -> Result<Source, ImportError> {
    let bad = |e: tiff::TiffError| match e {
        tiff::TiffError::IoError(e) if e.kind() != io::ErrorKind::UnexpectedEof => ImportError::Io(e),
        e => ImportError::Format(e.to_string()),
    };
    let mut limits = Limits::default();
    limits.decoding_buffer_size = MAX_SIDE * MAX_SIDE * 8;
    let mut d = Decoder::new(BufReader::new(File::open(path)?)).map_err(bad)?.with_limits(limits);
    let (w, h) = d.dimensions().map_err(bad)?;
    let (w, h) = (w as usize, h as usize);
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(ImportError::Size);
    }
    fn floats<T: Copy>(v: Vec<T>, f: impl Fn(T) -> f32) -> Vec<f32> {
        v.into_iter().map(f).collect()
    }
    let (values, metres, coarse) = match d.read_image().map_err(bad)? {
        DecodingResult::U8(v) => (floats(v, f32::from), false, true),
        DecodingResult::U16(v) => (floats(v, f32::from), false, false),
        DecodingResult::U32(v) => (floats(v, |x| x as f32), false, false),
        DecodingResult::I16(v) => (floats(v, f32::from), true, false),
        DecodingResult::I32(v) => (floats(v, |x| x as f32), true, false),
        DecodingResult::F32(v) => (v, true, false),
        DecodingResult::F64(v) => (floats(v, |x| x as f32), true, false),
        _ => return Err(ImportError::Format("unsupported TIFF sample type".into())),
    };
    // Bei mehreren Kanälen zählt der erste.
    let pixels = w * h;
    let channels = values.len().checked_div(pixels).unwrap_or(0);
    let values = if channels > 1 { values.into_iter().step_by(channels).take(pixels).collect() } else { values };
    Source::new(w, h, values, metres, coarse)
}

impl Source {
    fn new(width: usize, height: usize, mut v: Vec<f32>, metres: bool, coarse: bool) -> Result<Self, ImportError> {
        if width < 2 || height < 2 || width > MAX_SIDE || height > MAX_SIDE || v.len() != width * height {
            return Err(ImportError::Size);
        }
        // Lücken in Geodaten stehen als NaN oder als Werte wie -9999 und -3.4e38 in der Datei.
        let valid = |x: f32| x.is_finite() && (!metres || (-9000.0..=9000.0).contains(&x));
        let range = v
            .iter()
            .filter(|x| valid(**x))
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
        if range.0 > range.1 {
            return Err(ImportError::Format("no valid heights".into()));
        }
        for x in &mut v {
            if !valid(*x) {
                *x = range.0;
            }
        }
        Ok(Self { width, height, values: v, range, metres, coarse })
    }

    /// Sinnvolle Vorgabe: Geodaten behalten ihren Höhenunterschied, der tiefste Punkt liegt bei 0.
    pub fn suggest(&self, cells: usize) -> Placement {
        let high = if self.metres { (self.range.1 - self.range.0).clamp(1.0, MAX_HEIGHT) } else { 150.0 };
        Placement { cells, low: 0.0, high, stretch: false, smooth: if self.coarse { 4.0 } else { 0.0 } }
    }

    pub fn terrain(&self, p: &Placement) -> Terrain {
        let n = p.cells + 1;
        let span = self.range.1 - self.range.0;
        let k = if span > 0.0 { (p.high - p.low) / span } else { 0.0 };
        let mut v = self.sample(n, p.stretch);
        // Je zwei Durchgänge in beiden Richtungen ergeben eine weiche Glocke.
        let radius = p.smooth.clamp(0.0, 50.0).round() as usize;
        if radius > 0 {
            for _ in 0..4 {
                v = transpose(&average_rows(&v, n, radius), n);
            }
        }
        v.par_iter_mut().for_each(|h| *h = (p.low + (*h - self.range.0) * k).clamp(MIN_HEIGHT, MAX_HEIGHT));
        let mut t = Terrain::new(p.cells, 0.0);
        let rect = t.full_rect();
        for z in rect.z0..=rect.z1 {
            for x in rect.x0..=rect.x1 {
                t.set_height(x, z, v[z * n + x]);
            }
        }
        t
    }

    /// Graustufen für die Vorschau.
    pub fn preview(&self, side: usize, stretch: bool) -> Vec<u8> {
        let span = (self.range.1 - self.range.0).max(f32::MIN_POSITIVE);
        self.sample(side, stretch).into_iter().map(|v| ((v - self.range.0) / span * 255.0) as u8).collect()
    }

    /// `n` × `n` Werte, erste und letzte Spalte liegen genau auf dem Bildrand.
    fn sample(&self, n: usize, stretch: bool) -> Vec<f32> {
        let (mut w, mut h) = ((self.width - 1) as f32, (self.height - 1) as f32);
        let (mut x0, mut y0) = (0.0, 0.0);
        if !stretch {
            let side = w.min(h);
            (x0, y0) = ((w - side) * 0.5, (h - side) * 0.5);
            (w, h) = (side, side);
        }
        let columns = weights(x0, w, n, self.width);
        let rows = weights(y0, h, n, self.height);
        // Erst die Zeilen schmaler machen, dann in der Höhe zusammenfassen.
        let narrow: Vec<f32> = self
            .values
            .par_chunks(self.width)
            .flat_map_iter(|line| {
                columns.iter().map(|c| c.iter().map(|(i, k)| line[*i] * k).sum::<f32>()).collect::<Vec<_>>()
            })
            .collect();
        rows.par_iter()
            .flat_map_iter(|r| {
                (0..n).map(|x| r.iter().map(|(i, k)| narrow[i * n + x] * k).sum::<f32>()).collect::<Vec<_>>()
            })
            .collect()
    }
}

/// Gewichte eines Dreiecksfilters: beim Vergrößern linear, beim Verkleinern gemittelt.
fn weights(start: f32, length: f32, n: usize, limit: usize) -> Vec<Vec<(usize, f32)>> {
    let step = length / (n - 1) as f32;
    let reach = step.max(1.0);
    (0..n)
        .map(|i| {
            let at = start + i as f32 * step;
            let lo = (at - reach).ceil().max(0.0) as usize;
            let hi = ((at + reach).floor() as usize).min(limit - 1);
            let mut w: Vec<_> =
                (lo..=hi).map(|j| (j, 1.0 - (j as f32 - at).abs() / reach)).filter(|(_, k)| *k > 0.0).collect();
            let sum: f32 = w.iter().map(|(_, k)| k).sum();
            for (_, k) in &mut w {
                *k /= sum;
            }
            w
        })
        .collect()
}

fn average_rows(v: &[f32], n: usize, radius: usize) -> Vec<f32> {
    v.par_chunks(n)
        .flat_map_iter(|line| {
            let mut sums = Vec::with_capacity(n + 1);
            sums.push(0.0f64);
            for x in line {
                sums.push(sums[sums.len() - 1] + f64::from(*x));
            }
            (0..n)
                .map(|i| {
                    // Zum Rand hin schmaler, damit die Kante nicht wegkippt.
                    let r = radius.min(i).min(n - 1 - i);
                    ((sums[i + r + 1] - sums[i - r]) / (2 * r + 1) as f64) as f32
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn transpose(v: &[f32], n: usize) -> Vec<f32> {
    (0..n).into_par_iter().flat_map_iter(|x| (0..n).map(move |z| v[z * n + x])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("blockora-import-{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("Ordner");
        d
    }

    /// Rampe entlang X, jede Zeile gleich.
    fn ramp(w: usize, h: usize) -> Vec<u16> {
        (0..w * h).map(|i| ((i % w) * 65535 / (w - 1)) as u16).collect()
    }

    fn near(a: f32, b: f32, e: f32) {
        assert!((a - b).abs() <= e, "{a} statt {b}");
    }

    #[test]
    fn png16_keeps_position_and_height() {
        let p = dir().join("a.png");
        image::ImageBuffer::<image::Luma<u16>, _>::from_raw(513, 513, ramp(513, 513))
            .expect("Bild")
            .save(&p)
            .expect("PNG");
        let s = read(&p).expect("lesen");
        assert!(!s.metres && !s.coarse);
        let t = s.terrain(&Placement { low: -20.0, high: 80.0, ..s.suggest(256) });
        near(t.sample(-128.0, 0.0), -20.0, 0.2);
        near(t.sample(0.0, 50.0), 30.0, 0.1);
        near(t.sample(128.0, -128.0), 80.0, 0.2);
    }

    #[test]
    fn crop_takes_the_middle_and_stretch_everything() {
        let s = Source::new(1025, 257, ramp(1025, 257).into_iter().map(f32::from).collect(), false, false).expect("ok");
        let p = Placement { low: 0.0, high: 100.0, ..s.suggest(256) };
        near(s.terrain(&p).sample(-128.0, 0.0), 37.5, 0.1);
        near(s.terrain(&Placement { stretch: true, ..p }).sample(-128.0, 0.0), 0.0, 0.5);
    }

    #[test]
    fn geotiff_heights_are_metres_and_gaps_are_filled() {
        let p = dir().join("b.tif");
        let mut v: Vec<f32> = (0..300 * 300).map(|i| 600.0 + (i % 300) as f32).collect();
        v[5] = -9999.0;
        v[6] = f32::NAN;
        let mut out = File::create(&p).expect("Datei");
        tiff::encoder::TiffEncoder::new(&mut out)
            .and_then(|mut e| e.write_image::<tiff::encoder::colortype::Gray32Float>(300, 300, &v))
            .expect("TIFF");
        let s = read(&p).expect("lesen");
        assert!(s.metres);
        assert_eq!(s.range, (600.0, 899.0));
        let place = s.suggest(512);
        assert_eq!((place.low, place.high), (0.0, 299.0));
        near(s.terrain(&place).height_range().1, 299.0, 0.01);
    }

    #[test]
    fn raw_from_our_own_export_and_broken_files() {
        let mut t = Terrain::new(256, 0.0);
        t.set_height(10, 20, 40.0);
        let s = raw(&crate::heightmap::unity(&t, 257).raw_le(), false).expect("RAW");
        assert_eq!((s.width, s.height), (257, 257));
        // Der Unity-Export ist in X gespiegelt.
        near(s.terrain(&Placement { high: 40.0, ..s.suggest(256) }).height(256 - 10, 20), 40.0, 0.01);
        assert!(matches!(raw(&[0; 10], false), Err(ImportError::NotSquare)));
        assert!(matches!(raw(&[], false), Err(ImportError::Size)));
        for name in ["kaputt.png", "kaputt.tif"] {
            let p = dir().join(name);
            std::fs::write(&p, b"kein Bild").expect("schreiben");
            assert!(matches!(read(&p), Err(ImportError::Format(_))), "{name}");
        }
        assert!(matches!(read(&dir().join("fehlt.png")), Err(ImportError::Io(_))));
    }

    #[test]
    fn smoothing_removes_steps() {
        let v: Vec<f32> = (0..257 * 257).map(|i| ((i % 257) / 32).min(7) as f32).collect();
        let s = Source::new(257, 257, v, false, true).expect("ok");
        let step = |t: &Terrain| (1..257).map(|x| (t.height(x, 9) - t.height(x - 1, 9)).abs()).fold(0.0, f32::max);
        let p = Placement { high: 80.0, ..s.suggest(256) };
        assert!(step(&s.terrain(&Placement { smooth: 0.0, ..p })) > 9.0);
        assert!(step(&s.terrain(&p)) < 2.0);
    }
}

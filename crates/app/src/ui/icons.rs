//! Alle Symbole als Linienzeichnungen auf einem 24er-Raster, damit sie in
//! Strichstärke und Stil einheitlich sind und in jeder Größe scharf bleiben.
//!
//! Befehle: `M x y` ansetzen, `L x y` Linie, `Q cx cy x y` Kurve, `Z` schließen,
//! `E cx cy rx ry` Ellipse.

use bevy_egui::egui::{
    Color32, Painter, Pos2, Rect, Stroke, Vec2,
    epaint::{PathShape, PathStroke},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon(&'static str);

macro_rules! icons {
    ($($name:ident = $path:literal;)*) => {
        $(pub const $name: Icon = Icon($path);)*
        #[cfg(test)]
        const ALL: &[(&str, Icon)] = &[$((stringify!($name), $name)),*];
    };
}

icons! {
    SELECT = "M 5 3 L 19 10.5 L 12.5 12.5 L 9.5 19.5 Z";
    RAISE = "M 2 20 L 6 20 Q 12 9 18 20 L 22 20 M 12 11 L 12 3 M 8.5 6.5 L 12 3 L 15.5 6.5";
    LOWER = "M 2 12 L 6 12 Q 12 25 18 12 L 22 12 M 12 3 L 12 13 M 8.5 9.5 L 12 13 L 15.5 9.5";
    SMOOTH = "M 2 8 L 5 4 L 8 9 L 11 4 L 14 9 L 17 5 L 22 8 M 2 17 Q 7 12 12 17 Q 17 22 22 17";
    FLATTEN = "M 2 19 L 22 19 M 12 3 L 12 13 M 8 9.5 L 12 13.5 L 16 9.5";
    SLOPE = "M 2 19 L 22 19 L 22 6 Z M 6 11 L 14 5.8 M 10.5 5 L 14 5.8 L 13 9.2";
    NOISE = "M 2 13 L 5 8 L 8 17 L 11 5 L 14 18 L 17 8 L 19.5 14 L 22 11";
    HOLE = "M 2 8 L 6 8 M 18 8 L 22 8 E 12 8 6 2.6 M 6 8 L 8.5 20 M 18 8 L 15.5 20";
    FILL = "M 2 8 L 22 8 M 6 8 L 8.5 20 L 15.5 20 L 18 8 M 12 11 L 12 17 M 9 14 L 15 14";
    MOUNTAIN = "M 2 20 L 9 5 L 13.5 14 L 16 10 L 22 20 Z M 6.6 10.2 L 9 12 L 11.3 9.8";
    HILL = "M 2 18 Q 12 -1 22 18 Z";
    VALLEY = "M 2 6 Q 8 6 12 18 Q 16 6 22 6";
    CANYON = "M 2 6 L 8 6 L 9.5 19 L 14.5 19 L 16 6 L 22 6";
    CRATER = "M 2 19 L 7 8 Q 12 17 17 8 L 22 19 Z";
    PLATEAU = "M 2 19 L 7 8 L 17 8 L 22 19 Z";
    ISLAND = "M 5 14 Q 12 -1 19 14 M 2 14 L 22 14 M 4 19 Q 8 16 12 19 Q 16 22 20 19";
    RIVER = "M 8 2 Q 2 9 9 13 Q 15 16 9 22 M 15 2 Q 9 8 16 12 Q 23 16 17 22";
    WATER = "M 12 3 Q 5 11 5 15 Q 5 21 12 21 Q 19 21 19 15 Q 19 11 12 3 Z";
    LAVA = "M 12 2 Q 13 7 16.5 10 Q 19 13 19 15.5 Q 19 21.5 12 21.5 Q 5 21.5 5 15.5 Q 5 12 8 9.5 Q 8.5 12 10.5 12.5 Q 13 8 12 2 Z";
    SWAMP = "M 2 19 Q 7 16 12 19 Q 17 22 22 19 M 8 16 L 8 7 M 12.5 17.5 L 12.5 3 M 17 18.5 L 17 9 M 8 10 L 5 7 M 12.5 8 L 16 5";
    ICE = "M 12 2.5 L 12 21.5 M 3.8 7.2 L 20.2 16.8 M 20.2 7.2 L 3.8 16.8 M 9.5 4 L 12 6.5 L 14.5 4 M 9.5 20 L 12 17.5 L 14.5 20";
    CUBE = "M 12 2.5 L 20.5 7 L 20.5 17 L 12 21.5 L 3.5 17 L 3.5 7 Z M 3.5 7 L 12 11.5 L 20.5 7 M 12 11.5 L 12 21.5";
    WEDGE = "M 2.5 19 L 14 19 L 21.5 15 L 21.5 5 L 14 9 Z M 14 9 L 14 19 M 2.5 19 L 10 15 L 21.5 5";
    STAIRS = "M 3 20 L 3 16 L 8 16 L 8 12 L 13 12 L 13 8 L 18 8 L 18 4 L 21 4 L 21 20 Z";
    CYLINDER = "E 12 5.5 7 2.8 M 5 5.5 L 5 18.5 Q 5 21.3 12 21.3 Q 19 21.3 19 18.5 L 19 5.5";
    WALL = "M 3 6 L 21 6 L 21 18 L 3 18 Z M 3 12 L 21 12 M 12 6 L 12 12 M 8 12 L 8 18 M 16 12 L 16 18";
    ARCH = "M 3 20 L 3 4 L 21 4 L 21 20 L 16.5 20 L 16.5 14 Q 16.5 8.5 12 8.5 Q 7.5 8.5 7.5 14 L 7.5 20 Z";
    BRIDGE = "M 2 8 L 22 8 L 22 18 L 19.5 18 Q 19 11.5 12 11.5 Q 5 11.5 4.5 18 L 2 18 Z";
    DICE = "M 4 4 L 20 4 L 20 20 L 4 20 Z E 8.5 8.5 0.9 0.9 E 15.5 8.5 0.9 0.9 E 12 12 0.9 0.9 E 8.5 15.5 0.9 0.9 E 15.5 15.5 0.9 0.9";
    START = "E 12 6.5 3.5 3.5 M 5 21 L 5 18 Q 5 13 12 13 Q 19 13 19 18 L 19 21";
    ENEMY = "E 12 12 7 7 M 12 2 L 12 8 M 12 16 L 12 22 M 2 12 L 8 12 M 16 12 L 22 12";
    GOAL = "M 6 21 L 6 3 L 19 3 L 16 7.5 L 19 12 L 6 12";
    TRIGGER = "M 4 9 L 4 4 L 9 4 M 15 4 L 20 4 L 20 9 M 20 15 L 20 20 L 15 20 M 9 20 L 4 20 L 4 15 M 9 12 L 15 12 M 12 9 L 12 15";
    ROAD = "M 8 3 L 3 21 M 16 3 L 21 21 M 12 4 L 12 7.5 M 12 10.5 L 12 14 M 12 17 L 12 20.5";
    MEASURE = "M 3 16 L 16 3 L 21 8 L 8 21 Z M 7 12 L 9.5 14.5 M 10 9 L 12.5 11.5 M 13 6 L 15.5 8.5";
    GROUP = "M 3 3 L 21 3 L 21 21 L 3 21 Z M 6.5 6.5 L 13 6.5 L 13 13 L 6.5 13 Z M 13 10 L 17.5 10 L 17.5 17.5 L 10 17.5 L 10 13";
    UNGROUP = "M 3 3 L 11 3 L 11 11 L 3 11 Z M 13 13 L 21 13 L 21 21 L 13 21 Z M 15 9 L 20 4";
    PREFAB = "M 12 2.5 L 20.5 7 L 20.5 17 L 12 21.5 L 3.5 17 L 3.5 7 Z M 12 8 L 12 16 M 8 12 L 16 12";
    UNDO = "M 8 5 L 4 9 L 8 13 M 4 9 L 14 9 Q 20 9 20 14 Q 20 19 14 19 L 9 19";
    REDO = "M 16 5 L 20 9 L 16 13 M 20 9 L 10 9 Q 4 9 4 14 Q 4 19 10 19 L 15 19";
    PLAY = "M 7 4 L 19 12 L 7 20 Z";
    EXPORT = "M 12 15 L 12 3 M 7.5 7.5 L 12 3 L 16.5 7.5 M 4 14 L 4 20 L 20 20 L 20 14";
    MOVE = "M 12 3 L 12 21 M 3 12 L 21 12 M 9.5 5.5 L 12 3 L 14.5 5.5 M 9.5 18.5 L 12 21 L 14.5 18.5 M 5.5 9.5 L 3 12 L 5.5 14.5 M 18.5 9.5 L 21 12 L 18.5 14.5";
    ROTATE = "M 19 8 Q 16.5 4 12 4 Q 4 4 4 12 Q 4 20 12 20 Q 18.5 20 20 14 M 19.5 3 L 19 8 L 14 7.8";
    SCALE = "M 4 11 L 13 11 L 13 20 L 4 20 Z M 13 11 L 20 4 M 14.5 4 L 20 4 L 20 9.5";
    SNAP = "M 5 4 L 9.5 4 L 9.5 12 Q 9.5 15 12 15 Q 14.5 15 14.5 12 L 14.5 4 L 19 4 L 19 12 Q 19 20 12 20 Q 5 20 5 12 Z M 5 8 L 9.5 8 M 14.5 8 L 19 8";
    TRASH = "M 4 6 L 20 6 M 9 6 L 9 3.5 L 15 3.5 L 15 6 M 6 6 L 7 20.5 L 17 20.5 L 18 6 M 10 10 L 10.3 16.5 M 14 10 L 13.7 16.5";
    COPY = "M 9 9 L 20 9 L 20 20 L 9 20 Z M 15 9 L 15 4 L 4 4 L 4 15 L 9 15";
    GROUND = "M 3 20 L 21 20 M 12 3 L 12 15 M 7.5 11 L 12 15.5 L 16.5 11";
    FOLDER = "M 3 19 L 3 5 L 9 5 L 11 8 L 21 8 L 21 19 Z";
    FILE = "M 6 3 L 14 3 L 19 8 L 19 21 L 6 21 Z M 14 3 L 14 8 L 19 8";
    UP = "M 12 20 L 12 5 M 6 11 L 12 5 L 18 11";
}

fn parse(path: &str) -> Vec<(Vec<Vec2>, bool)> {
    let mut out: Vec<(Vec<Vec2>, bool)> = Vec::new();
    let mut it = path.split_ascii_whitespace();
    let mut open: Vec<Vec2> = Vec::new();
    while let Some(cmd) = it.next() {
        let mut num = || it.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match cmd {
            "M" => {
                if open.len() > 1 {
                    out.push((std::mem::take(&mut open), false));
                }
                open = vec![Vec2::new(num(), num())];
            }
            "L" => open.push(Vec2::new(num(), num())),
            "Q" => {
                let (q, end) = (Vec2::new(num(), num()), Vec2::new(num(), num()));
                let start = open.last().copied().unwrap_or(q);
                open.extend((1..=10).map(|i| {
                    let t = i as f32 / 10.0;
                    let u = 1.0 - t;
                    start * (u * u) + q * (2.0 * u * t) + end * (t * t)
                }));
            }
            "Z" => out.push((std::mem::take(&mut open), true)),
            "E" => {
                let (c, r) = (Vec2::new(num(), num()), Vec2::new(num(), num()));
                let ring = (0..24).map(|i| c + r * Vec2::angled(i as f32 / 24.0 * std::f32::consts::TAU));
                out.push((ring.collect(), true));
            }
            _ => {}
        }
    }
    if open.len() > 1 {
        out.push((open, false));
    }
    out
}

impl Icon {
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        let k = rect.width().min(rect.height()) / 24.0;
        let origin = rect.center() - Vec2::splat(12.0 * k);
        let stroke = PathStroke::from(Stroke::new((1.55 * k).max(1.1), color));
        for (points, closed) in parse(self.0) {
            let points: Vec<Pos2> = points.into_iter().map(|p| origin + p * k).collect();
            painter.add(PathShape { points, closed, fill: Color32::TRANSPARENT, stroke: stroke.clone() });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_parse_and_stay_on_grid() {
        for (name, icon) in ALL {
            for t in icon.0.split_ascii_whitespace() {
                assert!("MLQZE".contains(t) || t.parse::<f32>().is_ok(), "{name}: {t}");
            }
            let lines = parse(icon.0);
            assert!(!lines.is_empty(), "{name}");
            for p in lines.iter().flat_map(|l| &l.0) {
                assert!((0.0..=24.0).contains(&p.x) && (0.0..=24.0).contains(&p.y), "{name}: {p:?}");
            }
        }
    }
}

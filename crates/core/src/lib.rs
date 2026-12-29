//! Kern von Blockora: Weltmodell, Bearbeitung, Undo und Projektdateien.
//!
//! Koordinaten wie in glTF und Godot: rechtshändig, Y zeigt nach oben,
//! 1 Einheit = 1 Meter. Das Terrain ist um den Ursprung zentriert.

pub mod brush;
pub mod document;
pub mod generator;
pub mod landform;
pub mod mesh;
pub mod noise;
pub mod object;
pub mod project;
pub mod surface;
pub mod terrain;

pub use brush::{Brush, BrushKind};
pub use document::{Changes, Document, World};
pub use generator::GeneratorParams;
pub use landform::{Landform, LandformKind};
pub use mesh::TriMesh;
pub use object::{GrayObject, ObjectKind};
pub use surface::{Surface, SurfaceKind, SurfaceShape};
pub use terrain::{CHUNK_CELLS, GridRect, Terrain};

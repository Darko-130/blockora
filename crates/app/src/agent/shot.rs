//! Bilder für den Agenten. Eine eigene Kamera zeichnet in eine Textur, die
//! Ansicht des Benutzers bleibt dabei unverändert.

use super::Answer;
use crate::camera::{FOV_Y, OrbitCam};
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use std::io::Cursor;
use std::sync::{Arc, Mutex};

const SIZE: UVec2 = UVec2::new(1120, 800);

pub struct Shot {
    camera: Entity,
    image: Handle<Image>,
    /// Frames, seit alle Netze fertig sind.
    ready: u32,
    result: Option<Arc<Mutex<Option<Answer>>>>,
}

impl Shot {
    pub fn new(commands: &mut Commands, images: &mut Assets<Image>, cam: &OrbitCam) -> Self {
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let image = images.add(image);
        let camera = commands
            .spawn((
                Camera3d::default(),
                Camera { order: -1, ..default() },
                RenderTarget::Image(image.clone().into()),
                Projection::Perspective(PerspectiveProjection {
                    fov: FOV_Y.to_radians(),
                    near: 0.1,
                    far: 12000.0,
                    ..default()
                }),
                Tonemapping::None,
                DebandDither::Disabled,
                Transform::from_translation(cam.eye()).with_rotation(cam.rotation()),
            ))
            .id();
        Self { camera, image, ready: 0, result: None }
    }

    pub fn poll(&mut self, commands: &mut Commands, settled: bool) -> Option<Answer> {
        if let Some(r) = &self.result {
            return r.lock().ok()?.take();
        }
        self.ready = if settled { self.ready + 1 } else { 0 };
        // Neue Netze und Pipelines brauchen ein paar Frames bis zur Grafikkarte.
        if self.ready >= 6 {
            let slot = Arc::new(Mutex::new(None));
            self.result = Some(slot.clone());
            commands.spawn(Screenshot::image(self.image.clone())).observe(move |shot: On<ScreenshotCaptured>| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(encode(&shot.image));
                }
            });
        }
        None
    }

    pub fn clean_up(&self, commands: &mut Commands) {
        commands.entity(self.camera).despawn();
    }
}

fn encode(image: &Image) -> Answer {
    let png = || -> Result<Vec<u8>, String> {
        let img = image.clone().try_into_dynamic().map_err(|e| e.to_string())?.to_rgb8();
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    };
    match png() {
        Ok(bytes) => Answer::Image(base64(&bytes)),
        Err(e) => Answer::Error(format!("No picture: {e}")),
    }
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            let sign = ABC[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= c.len() { sign } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_the_standard() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(super::base64(a.as_bytes()), b);
        }
    }
}

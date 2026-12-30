//! Hintergrund-Threads für alles, was länger als einen Frame dauern kann.

use crate::editor::Action;
use crate::physics::Physics;
use bevy::prelude::Resource;
use blockora_core::project::ProjectError;
use blockora_core::{Terrain, World};
use blockora_export::import::{ImportError, Source};
use blockora_export::{ExportError, ExportReport};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub enum Done {
    Saved {
        path: PathBuf,
        state: u64,
        result: Result<(), ProjectError>,
        then: Option<Action>,
    },
    Autosaved {
        state: u64,
        result: Result<(), ProjectError>,
    },
    Loaded {
        path: PathBuf,
        recovered: bool,
        result: Result<World, ProjectError>,
    },
    Generated {
        terrain: Terrain,
        sea: bool,
        clear: bool,
    },
    HeightmapRead {
        path: PathBuf,
        result: Result<Source, ImportError>,
    },
    /// Neue Welt aus einer Heightmap.
    Built {
        world: Box<World>,
        name: String,
    },
    /// Stand, der jetzt im Godot-Projekt liegt.
    LiveSynced {
        state: u64,
        result: Result<usize, ExportError>,
    },
    Exported(Result<ExportReport, ExportError>),
    PhysicsReady(Box<Physics>),
    /// Der Thread ist unerwartet abgebrochen.
    Crashed,
}

#[derive(Clone, Default)]
pub struct Progress(Arc<AtomicU32>);

impl Progress {
    pub fn set(&self, v: f32) {
        self.0.store((v.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
    }
    pub fn get(&self) -> f32 {
        self.0.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

struct Active {
    id: u64,
    label: &'static str,
    progress: Progress,
    blocking: bool,
}

#[derive(Resource)]
pub struct Jobs {
    tx: Sender<(u64, Done)>,
    rx: Mutex<Receiver<(u64, Done)>>,
    active: Vec<Active>,
    next: u64,
}

impl Default for Jobs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx: Mutex::new(rx), active: Vec::new(), next: 0 }
    }
}

impl Jobs {
    /// `blocking` sperrt nur das Bearbeiten der Welt, die Oberfläche läuft weiter.
    pub fn spawn(
        &mut self,
        label: &'static str,
        blocking: bool,
        work: impl FnOnce(&Progress) -> Done + Send + 'static,
    ) {
        let id = self.next;
        self.next += 1;
        let progress = Progress::default();
        self.active.push(Active { id, label, progress: progress.clone(), blocking });
        let tx = self.tx.clone();
        let spawned = std::thread::Builder::new().name("blockora-job".into()).spawn(move || {
            let done = catch_unwind(AssertUnwindSafe(|| work(&progress))).unwrap_or(Done::Crashed);
            // Schlägt nur fehl, wenn die App gerade endet.
            let _ = tx.send((id, done));
        });
        if spawned.is_err() {
            let _ = self.tx.send((id, Done::Crashed));
        }
    }

    pub fn poll(&mut self) -> Option<Done> {
        let (id, done) = self.rx.get_mut().ok()?.try_recv().ok()?;
        self.active.retain(|a| a.id != id);
        Some(done)
    }

    pub fn is_blocking(&self) -> bool {
        self.active.iter().any(|a| a.blocking)
    }

    pub fn is_idle(&self) -> bool {
        self.active.is_empty()
    }

    pub fn current(&self) -> Option<(&'static str, f32)> {
        self.active.last().map(|a| (a.label, a.progress.get()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crashed_job_is_reported_and_unblocks() {
        let mut j = Jobs::default();
        j.spawn("x|x", true, |_| panic!("absichtlich"));
        assert!(j.is_blocking());
        let done = loop {
            if let Some(d) = j.poll() {
                break d;
            }
            std::thread::yield_now();
        };
        assert!(matches!(done, Done::Crashed) && j.is_idle());
    }
}

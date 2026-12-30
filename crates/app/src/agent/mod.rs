//! Verbindung für KI-Agenten über das Model Context Protocol (MCP).
//!
//! Der Agent startet `blockora --mcp` ([`bridge`]). Dieser Prozess reicht jeden
//! Werkzeugaufruf über einen Unix-Socket an die offene App weiter. Der Socket
//! liegt in einem Ordner, den nur der angemeldete Benutzer öffnen kann, und
//! existiert nur, solange die Freigabe im Programm eingeschaltet ist.

pub mod bridge;
mod shot;
mod tools;

use crate::camera::OrbitCam;
use crate::editor::{Drag, Editor};
use crate::jobs::Jobs;
use crate::playtest::Play;
use crate::settings::{Settings, runtime_dir};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So lange wartet ein Aufruf, während der Benutzer selbst etwas tut.
const PATIENCE: Duration = Duration::from_secs(30);
/// Obergrenze für Export, Speichern und Bilder.
const WORK_LIMIT: Duration = Duration::from_secs(110);

#[derive(Debug, Serialize, Deserialize)]
pub enum Answer {
    Ok(Value),
    /// PNG, Base64.
    Image(String),
    Error(String),
}

struct Request {
    tool: String,
    arguments: Value,
    reply: Sender<Answer>,
    since: Instant,
}

/// Aufruf, dessen Ergebnis erst nach mehreren Frames feststeht.
enum Work {
    /// Läuft in einem Hintergrund-Thread der App.
    Job(tools::Job),
    Shot(shot::Shot),
}

struct Server {
    path: PathBuf,
    stop: Arc<AtomicBool>,
}

#[derive(Resource, Default)]
pub struct Agent {
    server: Option<Server>,
    failed: bool,
    rx: Option<Mutex<Receiver<Request>>>,
    waiting: VecDeque<Request>,
    working: Option<(Request, Work)>,
    pub last_call: Option<Instant>,
}

pub fn socket_dir() -> PathBuf {
    runtime_dir().join("agents")
}

impl Server {
    fn start() -> io::Result<(Self, Receiver<Request>)> {
        let dir = socket_dir();
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        // Reste abgestürzter Programmläufe.
        for old in std::fs::read_dir(&dir)?.flatten().map(|e| e.path()) {
            if old.extension().is_some_and(|e| e == "sock") && UnixStream::connect(&old).is_err() {
                let _ = std::fs::remove_file(old);
            }
        }
        let path = dir.join(format!("{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let stopped = stop.clone();
        std::thread::Builder::new().name("blockora-agent".into()).spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                let _ = std::thread::Builder::new().name("blockora-agent-call".into()).spawn(move || {
                    // Ein Fehler heißt nur, dass der Agent nicht mehr zuhört.
                    let _ = serve(&stream, &tx);
                });
            }
        })?;
        Ok((Self { path, stop }, rx))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Weckt den wartenden Thread, damit er sich beendet.
        let _ = UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

#[derive(Deserialize)]
struct Call {
    tool: String,
    arguments: Value,
}

fn serve(stream: &UnixStream, tx: &Sender<Request>) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut line = String::new();
    BufReader::new(stream).take(8 << 20).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(());
    }
    let (reply, answers) = channel();
    let answer = match serde_json::from_str::<Call>(&line) {
        Ok(c) => {
            let request = Request { tool: c.tool, arguments: c.arguments, reply, since: Instant::now() };
            tx.send(request).map_err(io::Error::other)?;
            let gone = |_| Answer::Error("Blockora did not answer in time.".into());
            answers.recv_timeout(PATIENCE + WORK_LIMIT).unwrap_or_else(gone)
        }
        Err(e) => Answer::Error(e.to_string()),
    };
    let mut out = stream;
    writeln!(out, "{}", serde_json::to_string(&answer).map_err(io::Error::other)?)
}

impl Agent {
    pub fn is_running(&self) -> bool {
        self.server.is_some()
    }

    /// Startet oder beendet die Freigabe passend zur Einstellung.
    fn follow(&mut self, set: &mut Settings, ed: &mut Editor) {
        if !set.agents {
            self.server = None;
            self.rx = None;
            self.failed = false;
            for r in self.waiting.drain(..).chain(self.working.take().map(|(r, _)| r)) {
                let _ = r.reply.send(Answer::Error("The user has switched off access for agents.".into()));
            }
        } else if self.server.is_none() && !self.failed {
            match Server::start() {
                Ok((server, rx)) => (self.server, self.rx) = (Some(server), Some(Mutex::new(rx))),
                Err(e) => {
                    self.failed = true;
                    set.agents = false;
                    let text = set.language.t("KI-Verbindung nicht möglich|AI connection not possible");
                    ed.toast(format!("{text}: {}", set.language.io_error(&e)), true);
                }
            }
        }
    }
}

/// Der Benutzer arbeitet gerade selbst; dazwischenfunken würde stören.
fn busy(ed: &Editor, jobs: &Jobs, play: &Play) -> Option<&'static str> {
    if play.session.is_some() || ed.start_play.is_some() {
        Some("The user is in test mode.")
    } else if ed.dialog.is_some() {
        Some("A dialog is open in Blockora.")
    } else if ed.drag != Drag::None || ed.doc.is_editing() || !ed.road_points.is_empty() {
        Some("The user is editing right now.")
    } else if jobs.is_blocking() {
        Some("Blockora is busy.")
    } else {
        None
    }
}

#[expect(clippy::too_many_arguments, reason = "Bevy-System")]
pub fn run(
    mut commands: Commands,
    mut agent: ResMut<Agent>,
    mut ed: ResMut<Editor>,
    mut jobs: ResMut<Jobs>,
    mut set: ResMut<Settings>,
    mut images: ResMut<Assets<Image>>,
    cam: Res<OrbitCam>,
    play: Res<Play>,
    scene: Res<crate::view::Scene>,
) {
    let agent = &mut *agent;
    if set.agents != agent.is_running() || agent.failed {
        agent.follow(&mut set, &mut ed);
    }
    if let Some(rx) = agent.rx.as_mut().and_then(|r| r.get_mut().ok()) {
        agent.waiting.extend(rx.try_iter());
    }
    if let Some((request, work)) = &mut agent.working {
        let answer = match work {
            Work::Job(job) => job.poll(&ed, &jobs),
            Work::Shot(s) => s.poll(&mut commands, scene.is_settled()),
        };
        let late = request.since.elapsed() > PATIENCE + WORK_LIMIT;
        if let Some(a) = answer.or_else(|| late.then(|| Answer::Error("This took too long.".into()))) {
            if let Work::Shot(s) = work {
                s.clean_up(&mut commands);
            }
            let _ = request.reply.send(a);
            agent.working = None;
        }
        return;
    }
    let Some(request) = agent.waiting.front() else {
        return;
    };
    if let Some(why) = busy(&ed, &jobs, &play) {
        if request.since.elapsed() > PATIENCE
            && let Some(r) = agent.waiting.pop_front()
        {
            let _ = r.reply.send(Answer::Error(format!("{why} Try again in a moment.")));
        }
        return;
    }
    let Some(request) = agent.waiting.pop_front() else {
        return;
    };
    agent.last_call = Some(Instant::now());
    let work = match tools::run(&request.tool, request.arguments.clone(), &mut ed, &mut jobs, &set) {
        Ok(tools::Outcome::Done(v)) => {
            let _ = request.reply.send(Answer::Ok(v));
            return;
        }
        Ok(tools::Outcome::Job(job)) => Work::Job(job),
        Ok(tools::Outcome::Shot(view)) => {
            let cam = view.camera(&cam, ed.doc.terrain());
            Work::Shot(shot::Shot::new(&mut commands, &mut images, &cam))
        }
        Err(e) => {
            let _ = request.reply.send(Answer::Error(e));
            return;
        }
    };
    agent.working = Some((request, work));
}

/// Befehl, mit dem ein Agent Blockora startet. Im AppImage zählt die AppImage-Datei.
pub fn program() -> String {
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file());
    let path = appimage.or_else(|| std::env::current_exe().ok()).unwrap_or_else(|| "blockora".into());
    path.display().to_string()
}

pub fn claude_command(program: &str) -> String {
    let plain = program.chars().all(|c| c.is_alphanumeric() || "/._-+".contains(c));
    let quoted = if plain { program.to_owned() } else { format!("'{}'", program.replace('\'', r"'\''")) };
    format!("claude mcp add --scope user blockora -- {quoted} --mcp")
}

pub fn json_config(program: &str) -> String {
    let v = serde_json::json!({ "mcpServers": { "blockora": { "command": program, "args": ["--mcp"] } } });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn commands_survive_spaces_and_quotes() {
        assert!(claude_command("/opt/Blockora-x86_64.AppImage").ends_with("-- /opt/Blockora-x86_64.AppImage --mcp"));
        assert!(claude_command("/home/a/Meine Spiele/b'x").contains(r"'/home/a/Meine Spiele/b'\''x' --mcp"));
        assert!(json_config("/a b").contains("\"/a b\""));
    }
}

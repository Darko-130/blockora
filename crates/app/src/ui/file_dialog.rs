//! Dateiauswahl innerhalb der App. Sie braucht weder GTK noch ein
//! Desktop-Portal und funktioniert dadurch auf jedem System gleich.
//! Ordner werden in einem eigenen Thread gelesen (Netzlaufwerke!).

use super::{icons, theme, widgets};
use crate::editor::{Action, Dialog};
use crate::i18n::Lang;
use crate::settings::{Settings, home};
use bevy_egui::egui::{self, Align, Layout, RichText, ScrollArea, Ui};
use blockora_core::project::{EXTENSION, OLD_EXTENSION};
use blockora_export::import;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

pub enum Purpose {
    Open,
    Save {
        then: Option<Action>,
    },
    /// Heightmap auswählen.
    Import,
    /// Ordner wählen, danach zurück zu diesem Dialog.
    Folder {
        back: Box<Dialog>,
    },
}

pub enum Outcome {
    None,
    Cancel,
    Open(PathBuf),
    Import(PathBuf),
    Save(PathBuf),
    Folder(PathBuf),
}

struct Entry {
    name: String,
    is_dir: bool,
}

type Listing = io::Result<Vec<Entry>>;

pub struct FileDialog {
    pub purpose: Purpose,
    dir: PathBuf,
    path_text: String,
    name: String,
    entries: Option<Listing>,
    rx: Option<Mutex<Receiver<Listing>>>,
    confirm_overwrite: bool,
    new_folder: Option<String>,
    error: Option<String>,
    /// Beim Speichern ist der Name sofort markiert und überschreibbar.
    focus_name: bool,
}

fn read(dir: PathBuf, extensions: &'static [&'static str]) -> Listing {
    let mut out: Vec<Entry> = std::fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.path().is_dir();
            let ext = e.path().extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let fits = is_dir || extensions.contains(&ext.as_str());
            (fits && !name.starts_with('.')).then_some(Entry { name, is_dir })
        })
        .collect();
    out.sort_by_key(|e| (!e.is_dir, e.name.to_lowercase()));
    Ok(out)
}

impl FileDialog {
    fn new(purpose: Purpose, dir: Option<PathBuf>, name: String) -> Self {
        let dir = dir.filter(|d| d.is_dir()).unwrap_or_else(home);
        let focus_name = matches!(purpose, Purpose::Save { .. });
        let mut d = Self {
            purpose,
            focus_name,
            dir: PathBuf::new(),
            path_text: String::new(),
            name,
            entries: None,
            rx: None,
            confirm_overwrite: false,
            new_folder: None,
            error: None,
        };
        d.go(dir);
        d
    }

    pub fn open(set: &Settings) -> Self {
        Self::new(Purpose::Open, set.last_dir.clone(), String::new())
    }

    pub fn save(set: &Settings, name: &str, then: Option<Action>) -> Self {
        Self::new(Purpose::Save { then }, set.last_dir.clone(), name.to_owned())
    }

    pub fn import(set: &Settings) -> Self {
        Self::new(Purpose::Import, set.last_dir.clone(), String::new())
    }

    pub fn folder(dir: Option<PathBuf>, back: Dialog) -> Self {
        Self::new(Purpose::Folder { back: Box::new(back) }, dir, String::new())
    }

    fn go(&mut self, dir: PathBuf) {
        self.path_text = dir.display().to_string();
        self.dir = dir.clone();
        self.entries = None;
        self.confirm_overwrite = false;
        self.error = None;
        let (tx, rx) = channel();
        let extensions: &'static [&'static str] = match self.purpose {
            Purpose::Open | Purpose::Save { .. } => &[EXTENSION, OLD_EXTENSION],
            Purpose::Import => &import::EXTENSIONS,
            Purpose::Folder { .. } => &[],
        };
        std::thread::spawn(move || {
            let _ = tx.send(read(dir, extensions));
        });
        self.rx = Some(Mutex::new(rx));
    }

    fn target(&self) -> Option<PathBuf> {
        let name = self.name.trim();
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            return None;
        }
        if matches!(self.purpose, Purpose::Import) {
            return Some(self.dir.join(name));
        }
        let ext = format!(".{EXTENSION}");
        let name = if name.ends_with(&ext)
            || (matches!(self.purpose, Purpose::Open) && name.ends_with(&format!(".{OLD_EXTENSION}")))
        {
            name.to_owned()
        } else {
            name.to_owned() + &ext
        };
        Some(self.dir.join(name))
    }

    pub fn show(&mut self, ui: &mut Ui, lang: Lang) -> Outcome {
        if let Some(rx) = &mut self.rx
            && let Ok(rx) = rx.get_mut()
            && let Ok(list) = rx.try_recv()
        {
            self.entries = Some(list);
            self.rx = None;
        }
        let mut out = Outcome::None;
        let mut next = None;
        ui.set_width(640.0);
        ui.heading(lang.t(match self.purpose {
            Purpose::Open => "Welt öffnen|Open world",
            Purpose::Save { .. } => "Welt speichern|Save world",
            Purpose::Import => "Heightmap wählen|Choose heightmap",
            Purpose::Folder { .. } => "Ordner wählen|Choose folder",
        }));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if widgets::icon_button(ui, icons::UP, lang.t("Übergeordneter Ordner|Parent folder"), false).clicked()
                && let Some(p) = self.dir.parent()
            {
                next = Some(p.to_owned());
            }
            let edit = ui.add(widgets::field(&mut self.path_text).desired_width(ui.available_width() - 38.0));
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let p = PathBuf::from(self.path_text.trim());
                if p.is_dir() {
                    next = Some(p);
                } else {
                    self.error = Some(lang.t("Ordner nicht gefunden|Folder not found").into());
                }
            }
            if widgets::icon_button(ui, icons::FOLDER, lang.t("Neuer Ordner|New folder"), self.new_folder.is_some())
                .clicked()
            {
                self.new_folder = if self.new_folder.is_some() { None } else { Some(String::new()) };
            }
        });
        if let Some(name) = &mut self.new_folder {
            let mut create = false;
            ui.horizontal(|ui| {
                let r = ui.add(widgets::field(name).hint_text(lang.t("Ordnername|Folder name")).desired_width(280.0));
                create = ui.button(lang.t("Anlegen|Create")).clicked()
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            });
            if create && !name.trim().is_empty() && !name.contains('/') {
                let p = self.dir.join(name.trim());
                match std::fs::create_dir(&p) {
                    Ok(()) => {
                        self.new_folder = None;
                        next = Some(p);
                    }
                    Err(e) => self.error = Some(lang.io_error(&e)),
                }
            }
        }
        ui.add_space(2.0);
        egui::Frame::new().fill(theme::BAR).corner_radius(6).inner_margin(6).show(ui, |ui| {
            ScrollArea::vertical().max_height(300.0).min_scrolled_height(300.0).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                match &self.entries {
                    None => {
                        ui.spinner();
                    }
                    Some(Err(e)) => {
                        ui.colored_label(theme::DANGER, lang.io_error(e));
                    }
                    Some(Ok(list)) if list.is_empty() => {
                        ui.weak(lang.t(match self.purpose {
                            Purpose::Import => "Hier sind keine Heightmaps|No heightmaps here",
                            Purpose::Folder { .. } => "Hier sind keine Ordner|No folders here",
                            _ => "Hier sind keine Welten gespeichert|No worlds saved here",
                        }));
                    }
                    Some(Ok(list)) => {
                        for e in list {
                            let icon = if e.is_dir { icons::FOLDER } else { icons::FILE };
                            let r = widgets::row(ui, icon, &e.name, !e.is_dir && self.name == e.name);
                            if e.is_dir && r.clicked() {
                                next = Some(self.dir.join(&e.name));
                            } else if r.clicked() {
                                self.name = e.name.clone();
                                self.confirm_overwrite = false;
                            }
                            if !e.is_dir && r.double_clicked() {
                                match self.purpose {
                                    Purpose::Open => out = Outcome::Open(self.dir.join(&e.name)),
                                    Purpose::Import => out = Outcome::Import(self.dir.join(&e.name)),
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            });
        });
        let folder = matches!(self.purpose, Purpose::Folder { .. });
        let mut enter = false;
        if !folder {
            ui.horizontal(|ui| {
                ui.label(lang.t("Name|Name"));
                let mut field = widgets::field(&mut self.name).desired_width(f32::INFINITY).show(ui);
                let r = &field.response.response;
                if std::mem::take(&mut self.focus_name) {
                    r.request_focus();
                    let all = egui::text::CCursorRange::select_all(&field.galley);
                    field.state.cursor.set_char_range(Some(all));
                    field.state.clone().store(ui.ctx(), r.id);
                }
                enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if r.changed() {
                    self.confirm_overwrite = false;
                }
            });
        }
        if let Some(e) = &self.error {
            ui.colored_label(theme::DANGER, e);
        } else if self.confirm_overwrite {
            ui.colored_label(
                theme::DANGER,
                lang.t("Die Datei gibt es schon. Überschreiben?|The file already exists. Overwrite it?"),
            );
        }
        ui.add_space(6.0);
        widgets::line(ui, Layout::right_to_left(Align::Center), |ui| {
            let label = match self.purpose {
                Purpose::Open | Purpose::Import => "Öffnen|Open",
                Purpose::Save { .. } if self.confirm_overwrite => "Überschreiben|Overwrite",
                Purpose::Save { .. } => "Speichern|Save",
                Purpose::Folder { .. } => "Diesen Ordner nehmen|Use this folder",
            };
            let target = self.target();
            let ready = folder || target.is_some();
            let go = widgets::primary(ui, lang.t(label), ready).clicked() || (enter && ready);
            if go {
                match (&self.purpose, target) {
                    (Purpose::Folder { .. }, _) => out = Outcome::Folder(self.dir.clone()),
                    (Purpose::Open, Some(p)) if p.is_file() => out = Outcome::Open(p),
                    (Purpose::Import, Some(p)) if p.is_file() => out = Outcome::Import(p),
                    (Purpose::Open | Purpose::Import, _) => {
                        self.error = Some(lang.t("Datei nicht gefunden|File not found").into());
                    }
                    (Purpose::Save { .. }, Some(p)) => {
                        if p.exists() && !self.confirm_overwrite {
                            self.confirm_overwrite = true;
                        } else {
                            out = Outcome::Save(p);
                        }
                    }
                    _ => {}
                }
            }
            if ui.button(lang.t("Abbrechen|Cancel")).clicked() {
                out = Outcome::Cancel;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let kinds = match self.purpose {
                    Purpose::Import => import::EXTENSIONS.map(|e| format!(".{e}")).join("  "),
                    Purpose::Folder { .. } => String::new(),
                    _ => format!(".{EXTENSION}"),
                };
                ui.label(RichText::new(kinds).color(theme::WEAK).small());
            });
        });
        if let Some(d) = next {
            self.go(d);
        }
        out
    }
}

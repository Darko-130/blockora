//! Modale Fenster: Neu, Nachfrage, Export, Wiederherstellung, Hilfe.

use super::file_dialog::{FileDialog, Outcome, Purpose};
use super::{Cx, theme, widgets};
use crate::agent;
use crate::editor::{Action, Dialog, ExportForm, GodotForm, ImportForm, autosave_title, prefab_path};
use bevy_egui::egui::{self, Align, Color32, Grid, Id, Layout, Modal, RichText, Ui};
use blockora_core::terrain::{MAX_HEIGHT, MIN_HEIGHT, WORLD_SIZES};
use blockora_export::{Engine, ExportOptions, live};
use std::path::PathBuf;

fn buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(10.0);
    widgets::line(ui, Layout::right_to_left(Align::Center), add);
}

pub fn show(ctx: &egui::Context, cx: &mut Cx) {
    let Some(mut dialog) = cx.ed.dialog.take() else {
        return;
    };
    let lang = cx.lang;
    let mut keep = true;
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(18);
    let response = Modal::new(Id::new("dialog")).backdrop_color(Color32::from_black_alpha(130)).frame(frame).show(ctx, |ui| {
        match &mut dialog {
            Dialog::New { cells, ocean } => {
                ui.set_width(380.0);
                ui.heading(lang.t("Neue Welt|New world"));
                ui.add_space(6.0);
                ui.label(lang.t("Größe|Size"));
                let labels = WORLD_SIZES.map(|s| (s, format!("{s} m")));
                let options: Vec<_> = labels.iter().map(|(s, l)| (*s, l.as_str())).collect();
                widgets::segmented(ui, cells, &options);
                ui.label(lang.t("Untergrund|Ground"));
                let base = [(false, lang.t("Flaches Land|Flat land")), (true, lang.t("Meer|Ocean"))];
                widgets::segmented(ui, ocean, &base);
                buttons(ui, |ui| {
                    if widgets::primary(ui, lang.t("Anlegen|Create"), true).clicked() {
                        cx.ed.perform(Action::New { cells: *cells, ocean: *ocean }, cx.jobs, cx.set);
                        keep = false;
                    }
                    keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
                });
            }
            Dialog::Unsaved(action) => {
                ui.set_width(400.0);
                ui.heading(lang.t("Änderungen speichern?|Save changes?"));
                ui.label(lang.t(
                    "Diese Welt hat ungespeicherte Änderungen. Ohne Speichern gehen sie verloren.|This world has unsaved changes. They are lost if you do not save.",
                ));
                buttons(ui, |ui| {
                    if widgets::primary(ui, lang.t("Speichern|Save"), true).clicked() {
                        cx.ed.save(Some(action.clone()), cx.jobs, cx.set);
                        keep = false;
                    }
                    let discard = RichText::new(lang.t("Nicht speichern|Don't save")).color(theme::DANGER);
                    if ui.button(discard).clicked() {
                        cx.ed.perform(action.clone(), cx.jobs, cx.set);
                        keep = false;
                    }
                    keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
                });
            }
            Dialog::File(f) => match f.show(ui, lang) {
                Outcome::None => {}
                Outcome::Cancel => {
                    keep = false;
                    back(cx, f, None);
                }
                Outcome::Open(p) => {
                    keep = false;
                    cx.ed.load(p, false, cx.jobs);
                }
                Outcome::Import(p) => {
                    keep = false;
                    cx.ed.read_heightmap(p, cx.jobs);
                }
                Outcome::Save(p) => {
                    keep = false;
                    let then = match &mut f.purpose {
                        Purpose::Save { then } => then.take(),
                        _ => None,
                    };
                    cx.ed.save_to(p, then, cx.jobs);
                }
                Outcome::Folder(p) => {
                    keep = false;
                    back(cx, f, Some(p));
                }
            },
            Dialog::Export(form) => keep = export(ui, cx, form),
            Dialog::Recover(files) => {
                ui.set_width(460.0);
                ui.heading(lang.t("Nicht gespeicherte Welt gefunden|Unsaved world found"));
                ui.label(lang.t(
                    "Blockora wurde beim letzten Mal nicht normal beendet. Diese Sicherungen sind noch da:|Blockora was not closed normally last time. These backups are still available:",
                ));
                ui.add_space(4.0);
                let mut remove = None;
                for (i, f) in files.iter().enumerate() {
                    let title = autosave_title(f);
                    let title = if title.is_empty() { lang.t("Unbenannte Welt|Untitled world") } else { &title };
                    let age = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                    let minutes = age.map_or(0, |a| a.as_secs() / 60);
                    let (text, n) = if minutes < 120 {
                        ("vor # min|# min ago", minutes)
                    } else {
                        ("vor # h|# h ago", minutes / 60)
                    };
                    let when = lang.t(text).replace('#', &n.to_string());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).font(theme::medium(13.0)));
                        ui.weak(when);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(lang.t("Öffnen|Open")).clicked() {
                                cx.ed.load(f.clone(), true, cx.jobs);
                                keep = false;
                            }
                            if ui.button(RichText::new(lang.t("Löschen|Delete")).color(theme::DANGER)).clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = remove {
                    let f = files.remove(i);
                    if let Err(e) = std::fs::remove_file(f) {
                        cx.ed.toast(lang.io_error(&e), true);
                    }
                }
                keep &= !files.is_empty();
                buttons(ui, |ui| {
                    keep &= !ui
                        .button(lang.t("Später entscheiden|Decide later"))
                        .on_hover_text(lang.t("Die Sicherungen bleiben erhalten|The backups are kept"))
                        .clicked();
                });
            }
            Dialog::SavePrefab { name } => {
                ui.set_width(380.0);
                ui.heading(lang.t("Als Baustein speichern|Save as prefab"));
                ui.label(lang.t("Name|Name"));
                let field = ui.add(widgets::field(name).desired_width(f32::INFINITY).char_limit(40));
                if !field.has_focus() && !field.lost_focus() {
                    field.request_focus();
                }
                let safe = blockora_export::safe_name(name);
                let note = if !safe.is_empty() && prefab_path(&safe).exists() {
                    "Ein Baustein mit diesem Namen wird ersetzt|A prefab with this name will be replaced"
                } else {
                    "Bausteine stehen in allen Projekten zur Verfügung|Prefabs are available in all projects"
                };
                ui.label(RichText::new(lang.t(note)).small().color(theme::WEAK));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                buttons(ui, |ui| {
                    let ready = !safe.is_empty();
                    if widgets::primary(ui, lang.t("Speichern|Save"), ready).clicked() || (enter && ready) {
                        cx.ed.save_prefab(name, cx.set);
                        keep = false;
                    }
                    keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
                });
            }
            Dialog::DeletePrefab { name } => {
                ui.set_width(380.0);
                ui.heading(lang.t("Baustein löschen?|Delete prefab?"));
                ui.label(RichText::new(name.replace('_', " ")).font(theme::medium(13.0)));
                ui.label(lang.t(
                    "Das lässt sich nicht rückgängig machen. Bereits gesetzte Kopien bleiben erhalten.|This cannot be undone. Copies already placed are kept.",
                ));
                buttons(ui, |ui| {
                    if ui.button(RichText::new(lang.t("Löschen|Delete")).color(theme::DANGER)).clicked() {
                        cx.ed.delete_prefab(name, cx.set);
                        keep = false;
                    }
                    keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
                });
            }
            Dialog::Import(form) => keep = import(ui, cx, form),
            Dialog::Godot(form) => keep = godot(ui, cx, form),
            Dialog::Agent => keep = agents(ui, cx),
            Dialog::Help => {
                help(ui, cx);
                buttons(ui, |ui| keep &= !ui.button(lang.t("Schließen|Close")).clicked());
            }
        }
    });
    // Aktionen können bereits einen Folgedialog geöffnet haben. Escape bricht immer ab.
    if keep && !response.should_close() && cx.ed.dialog.is_none() {
        cx.ed.dialog = Some(dialog);
    }
}

/// Zurück zum Dialog, der den Ordner wissen wollte.
fn back(cx: &mut Cx, f: &mut FileDialog, dir: Option<PathBuf>) {
    let purpose = std::mem::replace(&mut f.purpose, Purpose::Open);
    if let Purpose::Folder { back } = purpose {
        let mut dialog = *back;
        match (&mut dialog, dir) {
            (Dialog::Export(form), Some(d)) => form.directory = d,
            (Dialog::Godot(form), Some(d)) => form.project = Some(d),
            _ => {}
        }
        cx.ed.dialog = Some(dialog);
    }
}

fn import(ui: &mut Ui, cx: &mut Cx, form: &mut ImportForm) -> bool {
    const SIDE: usize = 200;
    let lang = cx.lang;
    let mut keep = true;
    ui.set_width(560.0);
    ui.heading(lang.t("Heightmap importieren|Import heightmap"));
    ui.add_space(4.0);
    let fresh = form.preview.as_ref().is_some_and(|(stretch, _)| *stretch == form.place.stretch);
    if !fresh {
        let gray = form.source.preview(SIDE, form.place.stretch);
        let image = egui::ColorImage::from_gray([SIDE, SIDE], &gray);
        let texture = ui.ctx().load_texture("heightmap", image, egui::TextureOptions::LINEAR);
        form.preview = Some((form.place.stretch, texture));
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            if let Some((_, t)) = &form.preview {
                ui.add(egui::Image::new(t).corner_radius(6));
            }
            let s = &form.source;
            ui.label(RichText::new(format!("{} × {}", s.width, s.height)).small().color(theme::WEAK));
            if s.metres {
                let (lo, hi) = s.range;
                let text = lang.t("Höhen in der Datei|Heights in the file");
                ui.label(RichText::new(format!("{text}:\n{lo:.0} – {hi:.0} m")).small().color(theme::WEAK));
            }
        });
        ui.add_space(10.0);
        ui.vertical(|ui| {
            let p = &mut form.place;
            ui.label(lang.t("Größe|Size"));
            let labels = WORLD_SIZES.map(|s| (s, format!("{s} m")));
            let options: Vec<_> = labels.iter().map(|(s, l)| (*s, l.as_str())).collect();
            widgets::segmented(ui, &mut p.cells, &options);
            if form.source.width != form.source.height {
                let fit = [(false, lang.t("Zuschneiden|Crop")), (true, lang.t("Strecken|Stretch"))];
                widgets::segmented(ui, &mut p.stretch, &fit);
            }
            let (low, high) = (lang.t("Tiefster Punkt|Lowest point"), lang.t("Höchster Punkt|Highest point"));
            widgets::slider(ui, low, &mut p.low, MIN_HEIGHT..=MAX_HEIGHT, " m", 0, false);
            widgets::slider(ui, high, &mut p.high, MIN_HEIGHT..=MAX_HEIGHT, " m", 0, false);
            widgets::slider(ui, lang.t("Glätten|Smooth"), &mut p.smooth, 0.0..=20.0, " m", 0, false);
            ui.checkbox(&mut form.sea, lang.t("Mit Meer|With sea"));
            if form.sea {
                let level = lang.t("Meeresspiegel|Sea level");
                widgets::slider(ui, level, &mut form.sea_level, p.low.min(p.high)..=p.low.max(p.high), " m", 1, false);
            }
        });
    });
    buttons(ui, |ui| {
        if widgets::primary(ui, lang.t("Welt anlegen|Create world"), true).clicked() {
            cx.ed.build_from_heightmap(form, cx.jobs);
            keep = false;
        }
        keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
    });
    keep
}

/// Nummerierter Schritt einer Anleitung.
fn step(ui: &mut Ui, n: u32, text: &str) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(n.to_string()).font(theme::medium(13.0)).color(theme::ACCENT));
        ui.add(egui::Label::new(text).wrap());
    });
}

fn godot(ui: &mut Ui, cx: &mut Cx, form: &mut GodotForm) -> bool {
    let lang = cx.lang;
    let mut keep = true;
    ui.set_width(480.0);
    ui.heading(lang.t("Mit Godot verbinden|Connect to Godot"));
    ui.label(
        RichText::new(lang.t(
            "Änderungen erscheinen von selbst in deinen offenen Godot-Szenen, solange die Verbindung besteht.|Changes appear in your open Godot scenes by themselves while the connection is on.",
        ))
        .color(theme::WEAK),
    );
    ui.add_space(4.0);
    if let Some(l) = &cx.ed.live {
        let (project, scene) =
            (l.project.clone(), format!("res://blockora/{}.tscn", blockora_export::safe_name(&l.name)));
        ui.label(project.display().to_string());
        ui.add_space(6.0);
        if live::plugin_enabled(&project) {
            step(ui, 1, lang.t("Das Plugin ist eingeschaltet.|The plugin is switched on."));
        } else {
            step(ui, 1, lang.t("In Godot unter Projekt > Projekteinstellungen > Plugins „Blockora“ einschalten.|In Godot, switch on “Blockora” in Project > Project Settings > Plugins."));
        }
        step(
            ui,
            2,
            &lang.t("Diese Szene in dein Level ziehen: #|Drag this scene into your level: #").replace('#', &scene),
        );
        step(ui, 3, lang.t("Eigene Knoten in deinem Level anlegen, nicht in dieser Szene. Sie wird überschrieben.|Add your own nodes to your level, not to this scene. It is overwritten."));
        buttons(ui, |ui| {
            keep &= !widgets::primary(ui, lang.t("Fertig|Done"), true).clicked();
            if ui.button(lang.t("Trennen|Disconnect")).clicked() {
                cx.ed.live = None;
            }
        });
        return keep;
    }
    ui.label(lang.t("Godot-Projekt|Godot project"));
    let mut choose = false;
    widgets::line(ui, Layout::right_to_left(Align::Center), |ui| {
        choose = ui.button(lang.t("Wählen|Choose")).clicked();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let text = match &form.project {
                Some(p) => p.display().to_string(),
                None => lang.t("Noch kein Ordner gewählt|No folder chosen yet").to_owned(),
            };
            ui.add(egui::Label::new(text).truncate());
        });
    });
    let valid = form.project.as_deref().is_some_and(live::is_project);
    if form.project.is_some() && !valid {
        ui.colored_label(
            theme::DANGER,
            lang.t("In diesem Ordner liegt keine project.godot|There is no project.godot in this folder"),
        );
    }
    ui.label(lang.t("Name|Name"));
    ui.add(widgets::field(&mut form.name).desired_width(f32::INFINITY).char_limit(60));
    let named = !blockora_export::safe_name(&form.name).is_empty();
    let taken = form.project.as_deref().filter(|_| named).is_some_and(|p| live::scene_path(p, &form.name).exists());
    let note = if taken {
        "Die Welt mit diesem Namen im Projekt wird ersetzt|The world with this name in the project is replaced"
    } else {
        "Blockora schreibt nach addons/blockora und blockora/|Blockora writes to addons/blockora and blockora/"
    };
    ui.label(RichText::new(lang.t(note)).small().color(theme::WEAK));
    let mut connect = false;
    buttons(ui, |ui| {
        connect = widgets::primary(ui, lang.t("Verbinden|Connect"), valid && named).clicked();
        keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
    });
    if let (true, Some(p)) = (connect, form.project.clone()) {
        cx.ed.connect_godot(p, form.name.clone(), cx.set);
    }
    if choose {
        let copy = GodotForm { project: form.project.clone(), name: form.name.clone() };
        cx.ed.dialog = Some(Dialog::File(FileDialog::folder(form.project.clone(), Dialog::Godot(copy))));
        keep = false;
    }
    keep
}

/// Text zum Kopieren mit Knopf.
fn snippet(ui: &mut Ui, label: &str, copy: &str, text: &str) {
    widgets::line(ui, Layout::right_to_left(Align::Center), |ui| {
        if ui.button(copy).clicked() {
            ui.ctx().copy_text(text.to_owned());
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(label));
    });
    egui::Frame::new().fill(theme::BAR).corner_radius(6).inner_margin(8).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(text).monospace().size(11.5)).wrap());
    });
}

fn agents(ui: &mut Ui, cx: &mut Cx) -> bool {
    let lang = cx.lang;
    ui.set_width(520.0);
    ui.heading(lang.t("KI-Agent verbinden|Connect AI agent"));
    ui.add(
        egui::Label::new(
            RichText::new(lang.t(
                "Claude Code und andere Agenten mit MCP können dann in der offenen Welt bauen, Bilder davon ansehen, speichern und exportieren. Du siehst jeden Schritt und kannst ihn rückgängig machen.|Claude Code and other agents with MCP can then build in the open world, look at pictures of it, save and export. You see every step and can undo it.",
            ))
            .color(theme::WEAK),
        )
        .wrap(),
    );
    ui.add_space(4.0);
    ui.checkbox(&mut cx.set.agents, lang.t("Agenten dürfen die offene Welt bearbeiten|Agents may edit the open world"));
    ui.add_space(4.0);
    let program = agent::program();
    let copy = lang.t("Kopieren|Copy");
    snippet(
        ui,
        lang.t("Claude Code, einmal im Terminal|Claude Code, once in the terminal"),
        copy,
        &agent::claude_command(&program),
    );
    snippet(ui, lang.t("Andere Programme mit MCP|Other programs with MCP"), copy, &agent::json_config(&program));
    let mut keep = true;
    buttons(ui, |ui| keep = !widgets::primary(ui, lang.t("Fertig|Done"), true).clicked());
    keep
}

fn export(ui: &mut Ui, cx: &mut Cx, form: &mut ExportForm) -> bool {
    let lang = cx.lang;
    let mut keep = true;
    ui.set_width(460.0);
    ui.heading(lang.t("Exportieren|Export"));
    ui.add_space(4.0);
    widgets::segmented(ui, &mut form.engine, &Engine::ALL.map(|e| (e, e.name())));
    ui.label(RichText::new(lang.t(match form.engine {
        Engine::Godot => "Eine GLB-Datei. Godot erzeugt die Kollision beim Import automatisch.|One GLB file. Godot creates the collision automatically on import.",
        Engine::Unity => "GLB für Objekte und Flächen, dazu eine 16-Bit-Heightmap (RAW) und die Lochmaske.|GLB for objects and surfaces, plus a 16-bit heightmap (RAW) and the hole mask.",
        Engine::Unreal => "GLB für Objekte und Flächen, dazu eine 16-Bit-Heightmap (PNG) und die Lochmaske.|GLB for objects and surfaces, plus a 16-bit heightmap (PNG) and the hole mask.",
    })).color(theme::WEAK));
    ui.add_space(2.0);
    ui.label(lang.t("Name|Name"));
    ui.add(widgets::field(&mut form.name).desired_width(f32::INFINITY).char_limit(60));
    ui.label(lang.t("Zielordner|Target folder"));
    let mut choose = false;
    ui.horizontal(|ui| {
        widgets::line(ui, Layout::right_to_left(Align::Center), |ui| {
            choose = ui.button(lang.t("Wählen|Choose")).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(form.directory.display().to_string()).truncate());
            });
        });
    });
    let sizes = form.engine.heightmap_resolutions(cx.ed.doc.terrain().cells());
    if let Some(first) = sizes.first() {
        if !sizes.contains(&form.resolution) {
            form.resolution = *first;
        }
        ui.label(lang.t("Heightmap-Auflösung|Heightmap resolution"));
        let labels: Vec<_> = sizes.iter().map(|s| (*s, format!("{s} × {s}"))).collect();
        let options: Vec<_> = labels.iter().map(|(s, l)| (*s, l.as_str())).collect();
        widgets::segmented(ui, &mut form.resolution, &options);
        ui.checkbox(
            &mut form.terrain_mesh,
            lang.t("Terrain zusätzlich als Mesh in die GLB|Also include the terrain as a mesh in the GLB"),
        );
    }
    let folder = format!("{}_{}", blockora_export::safe_name(&form.name), form.engine.folder_suffix());
    let exists = form.directory.join(&folder).exists();
    let note = if exists {
        "Vorhandener Ordner wird aktualisiert:|Existing folder will be updated:"
    } else {
        "Neuer Ordner:|New folder:"
    };
    ui.label(RichText::new(format!("{} {folder}", lang.t(note))).small().color(theme::WEAK));
    let ready = !blockora_export::safe_name(&form.name).is_empty();
    buttons(ui, |ui| {
        if widgets::primary(ui, lang.t("Exportieren|Export"), ready).clicked() {
            cx.set.export_dir = Some(form.directory.clone());
            let opt = ExportOptions {
                engine: form.engine,
                directory: form.directory.clone(),
                name: form.name.clone(),
                terrain_mesh: form.terrain_mesh,
                heightmap_resolution: form.resolution,
                language: lang.export(),
            };
            cx.ed.export(opt, cx.jobs);
            keep = false;
        }
        keep &= !ui.button(lang.t("Abbrechen|Cancel")).clicked();
    });
    if choose {
        let copy = ExportForm {
            engine: form.engine,
            name: form.name.clone(),
            directory: form.directory.clone(),
            terrain_mesh: form.terrain_mesh,
            resolution: form.resolution,
        };
        cx.ed.dialog = Some(Dialog::File(FileDialog::folder(Some(form.directory.clone()), Dialog::Export(copy))));
        keep = false;
    }
    keep
}

fn help(ui: &mut Ui, cx: &Cx) {
    let lang = cx.lang;
    ui.set_width(620.0);
    ui.heading(lang.t("Steuerung|Controls"));
    ui.add_space(6.0);
    let left: &[(&'static str, &'static str)] = &[
        ("Rechte Maustaste|Right mouse", "Umsehen, dazu WASD, E/Q hoch/runter|Look around, with WASD, E/Q up/down"),
        ("Mittlere Maustaste|Middle mouse", "Drehen, mit Umschalt verschieben|Orbit, with Shift pan"),
        ("Alt + links|Alt + left", "Drehen ohne mittlere Taste|Orbit without middle button"),
        ("Mausrad|Wheel", "Zoom|Zoom"),
        ("F|F", "Auswahl oder Cursor in den Blick|Focus selection or cursor"),
        ("Strg + Mausrad|Ctrl + wheel", "Pinselgröße|Brush size"),
        ("Umschalt + Mausrad|Shift + wheel", "Pinselstärke|Brush strength"),
        ("1 – 9|1 – 9", "Terrain-Werkzeuge|Terrain tools"),
        ("Umschalt + 1 – 8|Shift + 1 – 8", "Landschaftsformen|Landforms"),
        ("Alt + 1 – 4|Alt + 1 – 4", "Flächen|Surfaces"),
        ("Alt + 5 – 8|Alt + 5 – 8", "Spielmarker|Gameplay markers"),
        ("Strg + 1 – 7|Ctrl + 1 – 7", "Objekte|Objects"),
    ];
    let right: &[(&'static str, &'static str)] = &[
        ("Q, M, G|Q, M, G", "Auswahl, Messen, Zufallswelt|Select, measure, random world"),
        ("Umschalt + Klick|Shift + click", "Auswahl ergänzen|Add to selection"),
        ("Doppelklick|Double-click", "Teil einer Gruppe wählen|Select part of a group"),
        ("Strg + A|Ctrl + A", "Alles auswählen|Select all"),
        ("Strg + G|Ctrl + G", "Gruppieren (Umschalt: auflösen)|Group (Shift: ungroup)"),
        ("W, E, R|W, E, R", "Verschieben, Drehen, Skalieren|Move, rotate, scale"),
        ("X|X", "Raster an/aus (Strg: kurz umkehren)|Snapping on/off (Ctrl inverts)"),
        ("Strg + Z|Ctrl + Z", "Rückgängig|Undo"),
        ("Strg + Y|Ctrl + Y", "Wiederholen|Redo"),
        ("Strg + D|Ctrl + D", "Duplizieren|Duplicate"),
        ("Entf|Del", "Löschen|Delete"),
        ("Ende|End", "Auf Boden setzen|Drop to ground"),
        ("Strg + N, O, S|Ctrl + N, O, S", "Neu, Öffnen, Speichern|New, open, save"),
        ("Strg + E|Ctrl + E", "Exportieren|Export"),
        ("F5|F5", "Testmodus (Umschalt: an der Kamera)|Test mode (Shift: at the camera)"),
    ];
    ui.columns(2, |c| {
        for (i, rows) in [left, right].into_iter().enumerate() {
            Grid::new(("help", i)).num_columns(2).spacing([12.0, 7.0]).show(&mut c[i], |ui| {
                for (key, what) in rows {
                    ui.label(RichText::new(lang.t(key)).font(theme::medium(12.0)).color(theme::ACCENT));
                    ui.add(egui::Label::new(RichText::new(lang.t(what)).size(12.0)).wrap());
                    ui.end_row();
                }
            });
        }
    });
}

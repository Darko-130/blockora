//! Wiederkehrende Bedienelemente.

use super::icons::Icon;
use super::theme;
use bevy_egui::egui::{
    Align2, Button, Color32, CornerRadius, DragValue, FontId, Layout, Margin, Response, RichText, Sense, Slider,
    Stroke, StrokeKind, TextEdit, Ui, Vec2, emath::Numeric,
};
use std::ops::RangeInclusive;

pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, active: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let on = ui.is_enabled();
    let bg = if active {
        theme::ACCENT_BG
    } else if r.hovered() && on {
        theme::HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 6, bg);
    let color = match (on, active, r.hovered()) {
        (false, ..) => theme::WEAK.gamma_multiply(0.45),
        (_, true, _) => theme::ACCENT,
        (_, _, true) => Color32::WHITE,
        _ => theme::TEXT,
    };
    icon.paint(ui.painter(), rect.shrink(5.0), color);
    r.on_hover_text(tip)
}

/// Werkzeugkachel mit Symbol und Beschriftung.
pub fn tile(ui: &mut Ui, icon: Icon, label: &str, active: bool, width: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(width, 50.0), Sense::click());
    let (bg, fg) = if active {
        (theme::ACCENT_BG, theme::ACCENT)
    } else if r.hovered() {
        (theme::HOVER, Color32::WHITE)
    } else {
        (Color32::TRANSPARENT, theme::TEXT)
    };
    let p = ui.painter();
    p.rect_filled(rect, 7, bg);
    if active {
        p.rect_stroke(rect, 7, Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.6)), StrokeKind::Inside);
    }
    let icon_rect = bevy_egui::egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 8.0), Vec2::splat(22.0));
    icon.paint(p, icon_rect, fg);
    let text = if active || r.hovered() { Color32::WHITE } else { theme::WEAK };
    p.text(rect.center_bottom() - Vec2::new(0.0, 5.0), Align2::CENTER_BOTTOM, label, FontId::proportional(10.5), text);
    r
}

pub fn row(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 25.0), Sense::click());
    let bg = if active {
        theme::ACCENT_BG
    } else if r.hovered() {
        theme::HOVER
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 5, bg);
    let icon_rect =
        bevy_egui::egui::Rect::from_center_size(rect.left_center() + Vec2::new(16.0, 0.0), Vec2::splat(16.0));
    icon.paint(&p, icon_rect, if active { theme::ACCENT } else { theme::WEAK });
    p.text(
        rect.left_center() + Vec2::new(31.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        theme::TEXT,
    );
    r
}

pub fn primary(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let text = RichText::new(label).font(theme::medium(13.0)).color(Color32::from_rgb(10, 26, 22));
    ui.add_enabled(enabled, Button::new(text).fill(theme::ACCENT).min_size(Vec2::new(90.0, 30.0)))
}

/// Schaltfläche mit Symbol und Text.
pub fn labeled(ui: &mut Ui, icon: Icon, label: &str, accent: bool, enabled: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let ink = if accent { Color32::from_rgb(10, 26, 22) } else { theme::TEXT };
        let g = ui.painter().layout_no_wrap(label.to_owned(), theme::medium(13.0), ink);
        let (rect, r) = ui.allocate_exact_size(Vec2::new(g.size().x + 44.0, 30.0), Sense::click());
        let fill = match (accent, r.hovered()) {
            (true, false) => theme::ACCENT,
            (true, true) => theme::ACCENT.lerp_to_gamma(Color32::WHITE, 0.15),
            (false, false) => theme::FIELD,
            (false, true) => theme::HOVER,
        };
        let p = ui.painter();
        p.rect_filled(rect, 6, fill);
        let at = bevy_egui::egui::Rect::from_center_size(rect.left_center() + Vec2::new(19.0, 0.0), Vec2::splat(16.0));
        icon.paint(p, at, ink);
        p.galley(rect.left_center() + Vec2::new(32.0, -g.size().y * 0.5), g, ink);
        r
    })
    .inner
}

/// Kleine Anzeige einer Verbindung: grüner Punkt, wenn alles übertragen ist.
pub fn link(ui: &mut Ui, label: &str, tip: &str, current: bool) -> Response {
    let g = ui.painter().layout_no_wrap(label.to_owned(), theme::medium(12.0), theme::TEXT);
    let (rect, r) = ui.allocate_exact_size(Vec2::new(g.size().x + 28.0, 26.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 6, if r.hovered() { theme::HOVER } else { theme::FIELD });
    p.circle_filled(rect.left_center() + Vec2::new(12.0, 0.0), 3.5, if current { theme::ACCENT } else { theme::WEAK });
    p.galley(rect.left_center() + Vec2::new(21.0, -g.size().y * 0.5), g, theme::TEXT);
    r.on_hover_text(tip)
}

/// Eine Zeile in fester Höhe. `with_layout` allein nähme die ganze restliche
/// Höhe, und Fenster würden dadurch nie wieder kleiner.
pub fn line(ui: &mut Ui, layout: Layout, add: impl FnOnce(&mut Ui)) {
    let size = Vec2::new(ui.available_width(), 30.0);
    ui.allocate_ui_with_layout(size, layout, add);
}

/// Einzeiliges Textfeld in der Höhe der übrigen Bedienelemente.
pub fn field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text).margin(Margin::symmetric(8, 5))
}

pub fn section(ui: &mut Ui, label: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(label).font(theme::medium(11.5)).color(theme::WEAK));
}

/// Beschriftung oben, darunter Regler mit Zahlenfeld über die volle Breite.
pub fn slider<N: Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut N,
    range: RangeInclusive<N>,
    suffix: &str,
    decimals: usize,
    log: bool,
) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(label);
        ui.spacing_mut().slider_width = (ui.available_width() - 74.0).max(60.0);
        ui.add(Slider::new(value, range).suffix(suffix).max_decimals(decimals).logarithmic(log))
    })
    .inner
}

pub fn percent(ui: &mut Ui, label: &str, value: &mut f32) -> Response {
    let mut p = (*value * 100.0).round();
    let r = slider(ui, label, &mut p, 0.0..=100.0, " %", 0, false);
    if r.changed() {
        *value = p / 100.0;
    }
    r
}

/// Drei Zahlenfelder nebeneinander. Gibt an, ob sich etwas geändert hat.
pub fn vec3(ui: &mut Ui, label: &str, v: &mut [f32; 3], speed: f32, range: RangeInclusive<f32>, suffix: &str) -> bool {
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
        ui.label(label);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 10.0) / 3.0;
            for (value, color) in v.iter_mut().zip([theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z]) {
                // Rundungsreste erscheinen sonst als „-0.00“.
                if value.abs() < 0.005 {
                    *value = 0.0;
                }
                let d = DragValue::new(value).speed(speed).range(range.clone()).max_decimals(2).suffix(suffix);
                let r = ui.add_sized(Vec2::new(w, 26.0), d);
                let strip = r.rect.with_max_x(r.rect.left() + 3.0);
                ui.painter().rect_filled(strip, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, color);
                changed |= r.changed();
            }
        });
    });
    changed
}

pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let before = *value;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let n = options.len() as f32;
        let w = (ui.available_width() - 4.0 * (n - 1.0)) / n;
        for (v, label) in options {
            let on = *value == *v;
            let text = RichText::new(*label).color(if on { theme::ACCENT } else { theme::TEXT });
            let fill = if on { theme::ACCENT_BG } else { theme::FIELD };
            if ui.add_sized(Vec2::new(w, 28.0), Button::new(text).fill(fill)).clicked() {
                *value = *v;
            }
        }
    });
    before != *value
}

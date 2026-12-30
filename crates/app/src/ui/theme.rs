//! Eigenes, ruhiges Dunkel-Theme mit einer Akzentfarbe.

use bevy_egui::egui::{
    self, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke,
    TextStyle, Vec2, style::WidgetVisuals,
};
use std::sync::Arc;

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const PANEL: Color32 = c(24, 26, 30);
pub const BAR: Color32 = c(19, 21, 24);
pub const FIELD: Color32 = c(36, 39, 45);
pub const HOVER: Color32 = c(47, 51, 58);
pub const LINE: Color32 = c(42, 45, 52);
pub const TEXT: Color32 = c(214, 218, 224);
pub const WEAK: Color32 = c(143, 150, 161);
pub const ACCENT: Color32 = c(74, 199, 166);
pub const ACCENT_BG: Color32 = c(31, 66, 59);
pub const DANGER: Color32 = c(232, 106, 96);
pub const AXIS_X: Color32 = c(226, 92, 92);
pub const AXIS_Y: Color32 = c(128, 196, 92);
pub const AXIS_Z: Color32 = c(92, 146, 232);

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let list: [(&str, &'static [u8]); 3] = [
        ("inter", include_bytes!("../../assets/fonts/Inter-Regular.ttf")),
        ("medium", include_bytes!("../../assets/fonts/Inter-Medium.ttf")),
        ("semibold", include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")),
    ];
    for (name, data) in list {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    fonts.families.insert(FontFamily::Proportional, vec!["inter".into()]);
    fonts.families.insert(FontFamily::Monospace, vec!["inter".into()]);
    for name in ["medium", "semibold"] {
        fonts.families.insert(FontFamily::Name(name.into()), vec![name.into(), "inter".into()]);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(style);
}

/// Zeichnet einmalig alle Zeichen in allen Größen, damit später kein Text in
/// seinen ersten Frames mit Lücken erscheint.
pub fn warm_up(ctx: &Context) {
    let id = egui::Id::new("glyphs");
    let done = (ctx.pixels_per_point() * 100.0) as u32;
    if ctx.data(|d| d.get_temp(id)) == Some(done) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, done));
    let chars: String = (' '..='~').chain("ÄÖÜäöüß°×–…•".chars()).collect();
    let fonts = [10.5, 11.0, 11.5, 12.0, 13.0]
        .map(FontId::proportional)
        .into_iter()
        .chain([11.5, 12.0, 13.0].map(medium))
        .chain([semibold(16.0)]);
    let p = ctx.layer_painter(egui::LayerId::background());
    for f in fonts {
        // Zeichen liegen auf Viertelpixeln; jede Lage ist ein eigenes Bild. Darum
        // einzeln setzen, sonst verschiebt das Vorgängerzeichen die Lage.
        // Manche Zeichen haben je nach Nachbarn eigene Formen (Klammern, ×, –).
        let texts = chars.chars().map(String::from).chain(["1×1 × 1–1 – (Aa) (1) A-A:1".to_owned()]);
        for text in texts {
            for quarter in 0..4 {
                let mut job = egui::text::LayoutJob::default();
                let format = egui::TextFormat::simple(f.clone(), Color32::TRANSPARENT);
                let x = quarter as f32 * 0.25 / ctx.pixels_per_point();
                job.append(&text, x, format);
                let _ = p.layout_job(job);
            }
        }
    }
}

fn style(s: &mut egui::Style) {
    s.text_styles = [
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(13.0)),
        (TextStyle::Heading, semibold(16.0)),
        (TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();
    s.spacing.item_spacing = Vec2::new(8.0, 7.0);
    s.spacing.button_padding = Vec2::new(10.0, 5.0);
    s.spacing.interact_size = Vec2::new(36.0, 26.0);
    s.spacing.menu_margin = Margin::same(6);
    s.spacing.window_margin = Margin::same(20);
    s.spacing.slider_rail_height = 4.0;
    s.spacing.tooltip_width = 300.0;
    s.interaction.tooltip_delay = 0.35;
    s.interaction.selectable_labels = false;
    s.animation_time = 0.1;

    let v = &mut s.visuals;
    let r = CornerRadius::same(6);
    let widget = |bg: Color32, fg: Color32, line: Color32| WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: bg,
        bg_stroke: Stroke::new(1.0, line),
        corner_radius: r,
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    };
    v.widgets.noninteractive = widget(PANEL, TEXT, LINE);
    v.widgets.inactive = widget(FIELD, TEXT, Color32::TRANSPARENT);
    // Kästchen und Reglerbahnen heben sich vom Hintergrund ab, Schaltflächen bleiben ruhig.
    v.widgets.inactive.bg_fill = Color32::from_rgb(58, 62, 71);
    v.widgets.hovered = widget(HOVER, Color32::WHITE, Color32::TRANSPARENT);
    v.widgets.active = widget(ACCENT_BG, Color32::WHITE, ACCENT);
    v.widgets.open = widget(HOVER, Color32::WHITE, Color32::TRANSPARENT);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.weak_text_color = Some(WEAK);
    v.hyperlink_color = ACCENT;
    v.panel_fill = PANEL;
    v.window_fill = c(29, 31, 36);
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(110) };
    v.extreme_bg_color = BAR;
    v.text_edit_bg_color = Some(FIELD);
    v.faint_bg_color = c(28, 30, 35);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
}

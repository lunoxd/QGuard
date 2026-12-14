//! Look and feel: light, flat, large Helvetica type. Status is a word plus a
//! coloured bar, never colour alone.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Response, RichText, Sense,
    Stroke, TextStyle, Ui,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0xF6, 0xF7, 0xF8);
pub const SIDEBAR: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF1);
pub const SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const HOVER: Color32 = Color32::from_rgb(0xEE, 0xF0, 0xF3);
pub const LINE: Color32 = Color32::from_rgb(0xDA, 0xDE, 0xE3);
pub const INK: Color32 = Color32::from_rgb(0x12, 0x15, 0x1A);
pub const SECONDARY: Color32 = Color32::from_rgb(0x5D, 0x66, 0x73);
pub const ACCENT: Color32 = Color32::from_rgb(0x1F, 0x4E, 0xD8);

pub const GOOD: Color32 = Color32::from_rgb(0x0B, 0x7A, 0x2E);
pub const WARNING: Color32 = Color32::from_rgb(0xA8, 0x5F, 0x00);
pub const SERIOUS: Color32 = Color32::from_rgb(0xC2, 0x41, 0x0C);
pub const CRITICAL: Color32 = Color32::from_rgb(0xC6, 0x28, 0x28);
/// AI predictions, so they never read as a rule-based alert.
pub const AI: Color32 = Color32::from_rgb(0x6D, 0x28, 0xD9);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Good,
    Neutral,
    Warning,
    Serious,
    Critical,
}

impl Level {
    pub fn color(self) -> Color32 {
        match self {
            Level::Good => GOOD,
            Level::Neutral => SECONDARY,
            Level::Warning => WARNING,
            Level::Serious => SERIOUS,
            Level::Critical => CRITICAL,
        }
    }
}

pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Page title.
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).family(bold()).size(25.0).color(INK));
    ui.add_space(14.0);
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).family(medium()).size(18.0).color(INK));
    ui.add_space(6.0);
}

pub fn secondary(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(SECONDARY)
}

/// A large figure with its label underneath.
pub fn figure(ui: &mut Ui, value: &str, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(value).family(bold()).size(30.0).color(color));
        ui.label(RichText::new(label).size(15.0).color(SECONDARY));
    });
}

/// A row of figures that wraps onto more lines when the window is narrow.
pub fn figures(ui: &mut Ui, items: &[(String, &str, Color32)]) {
    let cols = ((ui.available_width()/133.).floor() as usize).clamp(1,items.len().max(1));
    for chunk in items.chunks(cols) {
        ui.columns(cols, |cells|{
            for (cell,(value,label,color)) in cells.iter_mut().zip(chunk) {
                figure(cell,value,label,*color);
            }
        });
    }
}

/// Title that wraps, with a status word kept on the right.
pub fn row_head(ui: &mut Ui, title: &str, size: f32, level: Level, status: &str) {
    let word_w = 150.0_f32.min(ui.available_width() * 0.35);
    ui.horizontal_top(|ui| {
        let w = (ui.available_width() - word_w - ui.spacing().item_spacing.x).max(60.0);
        ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.add(egui::Label::new(RichText::new(title).family(medium()).size(size)).wrap());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            ui.add(egui::Label::new(RichText::new(status).family(medium()).color(level.color())).wrap());
        });
    });
}

/// Two columns side by side, or stacked when there is not room for both.
pub fn split(ui: &mut Ui, left_share: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let gap = 28.0;
    if ui.available_width() < 860.0 {
        left(ui);
        ui.add_space(gap);
        right(ui);
        return;
    }
    let lw = ((ui.available_width() - gap) * left_share).floor();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(lw, 0.0), egui::Layout::top_down(egui::Align::Min), left);
        ui.add_space((gap - ui.spacing().item_spacing.x * 2.0).max(0.0));
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), egui::Layout::top_down(egui::Align::Min), right);
    });
}

/// Status as a bold coloured word.
pub fn word(ui: &mut Ui, level: Level, text: &str) {
    ui.label(RichText::new(text).family(medium()).color(level.color()));
}

/// A full-width row with a status bar on the left. Returns the row's response (clickable).
pub fn row(ui: &mut Ui, level: Level, selected: bool, add: impl FnOnce(&mut Ui)) -> Response {
    let fill = if selected { HOVER } else { SURFACE };
    let inner = egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin { left: 18, right: 14, top: 10, bottom: 10 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    let rect = inner.response.rect;
    let bar = egui::Rect::from_min_size(rect.min, egui::vec2(5.0, rect.height()));
    ui.painter().rect_filled(bar, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, level.color());
    let resp = ui.interact(rect, ui.auto_id_with(("row", rect.min.x as i32, rect.min.y as i32)), Sense::click());
    if resp.hovered() && !selected {
        ui.painter().rect_stroke(rect, 6, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    }
    ui.add_space(6.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Sequential ramp (one hue, light to dark) for magnitudes on a light surface.
pub fn ramp(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lo = [0xD6, 0xE2, 0xFB];
    let hi = [0x14, 0x3B, 0xA8];
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(mix(lo[0], hi[0]), mix(lo[1], hi[1]), mix(lo[2], hi[2]))
}

/// Helvetica Neue from macOS: regular, medium and bold. Falls back to egui's font.
fn load_fonts(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read("/System/Library/Fonts/HelveticaNeue.ttc") else { return };
    let bytes: Arc<[u8]> = bytes.into();
    let mut defs = FontDefinitions::default();
    for (name, index) in [("hn-regular", 0u32), ("hn-medium", 10), ("hn-bold", 1)] {
        let mut data = FontData::from_owned(bytes.to_vec());
        data.index = index;
        defs.font_data.insert(name.into(), Arc::new(data));
    }
    // Keep egui's fonts behind ours for symbols Helvetica lacks.
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().cloned());
        v
    };
    defs.families.insert(FontFamily::Proportional, with("hn-regular"));
    defs.families.insert(medium(), with("hn-medium"));
    defs.families.insert(bold(), with("hn-bold"));
    ctx.set_fonts(defs);
}

pub fn apply(ctx: &egui::Context) {
    load_fonts(ctx);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(16.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(13.5, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(14.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(12.0, 8.0);
        style.spacing.button_padding = egui::vec2(14.0, 6.0);
        style.spacing.interact_size.y = 30.0;

        let v = &mut style.visuals;
        v.dark_mode = false;
        v.override_text_color = Some(INK);
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = SURFACE;
        v.faint_bg_color = Color32::from_rgb(0xF0, 0xF2, 0xF4);
        v.selection.bg_fill = Color32::from_rgb(0xDC, 0xE5, 0xFB);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.inactive.weak_bg_fill = SURFACE;
        v.widgets.inactive.bg_fill = SURFACE;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0xB8, 0xBF, 0xC8));
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0xE2, 0xE6, 0xEB);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.corner_radius = CornerRadius::same(6);
        }
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
    });
}

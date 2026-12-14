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

// Kept for older call sites.
pub const TEXT: Color32 = INK;
pub const MUTED: Color32 = SECONDARY;
pub const GOLD: Color32 = ACCENT;
pub const PANEL: Color32 = SURFACE;
pub const RAISED: Color32 = HOVER;
pub const HAIRLINE: Color32 = LINE;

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
    pub fn icon(self) -> &'static str {
        match self {
            Level::Good => "●",
            Level::Neutral => "○",
            Level::Warning => "▲",
            Level::Serious => "◆",
            Level::Critical => "✖",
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
    ui.label(RichText::new(text).family(bold()).size(34.0).color(INK));
    ui.add_space(20.0);
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).family(medium()).size(23.0).color(INK));
    ui.add_space(8.0);
}

pub fn secondary(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(SECONDARY)
}

/// A large figure with its label underneath.
pub fn figure(ui: &mut Ui, value: &str, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(value).family(bold()).size(52.0).color(color));
        ui.label(RichText::new(label).size(17.0).color(SECONDARY));
    });
}

/// Status as a bold coloured word.
pub fn word(ui: &mut Ui, level: Level, text: &str) {
    ui.label(RichText::new(text).family(medium()).color(level.color()));
}

/// Old helper name: status word.
pub fn status(ui: &mut Ui, level: Level, label: &str) {
    word(ui, level, label);
}

/// Kept for older call sites.
pub fn heading(ui: &mut Ui, t: &str, _subtitle: &str) {
    title(ui, t);
}

/// A full-width row with a status bar on the left. Returns the row's response (clickable).
pub fn row(ui: &mut Ui, level: Level, selected: bool, add: impl FnOnce(&mut Ui)) -> Response {
    let fill = if selected { HOVER } else { SURFACE };
    let inner = egui::Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin { left: 20, right: 16, top: 12, bottom: 12 })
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

/// Kept for older call sites: a plain white surface.
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(18))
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
            (TextStyle::Heading, FontId::new(26.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(18.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(18.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(16.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(12.0, 8.0);
        style.spacing.button_padding = egui::vec2(16.0, 8.0);
        style.spacing.interact_size.y = 34.0;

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

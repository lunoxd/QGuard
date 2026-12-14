//! Visual tokens for QGuard.
//!
//! The palette borrows from the inside of a dilution refrigerator: cold slate
//! surfaces and the gold-plated copper of the cryostat stages as the one accent.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Ui,
};

pub const BG: Color32 = Color32::from_rgb(0x1A, 0x22, 0x30);
pub const PANEL: Color32 = Color32::from_rgb(0x21, 0x2B, 0x3A);
pub const RAISED: Color32 = Color32::from_rgb(0x29, 0x35, 0x47);
pub const HAIRLINE: Color32 = Color32::from_rgb(0x35, 0x43, 0x57);
pub const TEXT: Color32 = Color32::from_rgb(0xE3, 0xE8, 0xEF);
pub const MUTED: Color32 = Color32::from_rgb(0x8E, 0x9B, 0xAE);
pub const GOLD: Color32 = Color32::from_rgb(0xC8, 0xA2, 0x5A);

// Status colours: always paired with an icon and a word, never colour alone.
pub const GOOD: Color32 = Color32::from_rgb(0x0A, 0xAC, 0x23);
pub const WARNING: Color32 = Color32::from_rgb(0xFB, 0xB3, 0x15);
pub const SERIOUS: Color32 = Color32::from_rgb(0xF1, 0x8A, 0x59);
pub const CRITICAL: Color32 = Color32::from_rgb(0xDC, 0x3C, 0x3D);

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
            Level::Neutral => MUTED,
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

/// Coloured icon followed by the label in normal text colour.
pub fn status(ui: &mut Ui, level: Level, label: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(level.icon()).color(level.color()));
        ui.label(RichText::new(label).color(TEXT));
    });
}

pub fn heading(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(26.0).strong().color(TEXT));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).color(MUTED));
    ui.add_space(18.0);
}

pub fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(17.0).strong().color(TEXT));
    ui.add_space(6.0);
}

/// A raised surface for grouping content.
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, HAIRLINE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
}

/// Sequential ramp (one hue, dark to light) for magnitudes on the dark surface.
pub fn ramp(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lo = [0x4A, 0x3D, 0x22];
    let hi = [0xF2, 0xDC, 0xA0];
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(mix(lo[0], hi[0]), mix(lo[1], hi[1]), mix(lo[2], hi[2]))
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.5, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(0x16, 0x1D, 0x29);
        v.faint_bg_color = Color32::from_rgb(0x25, 0x30, 0x41);
        v.selection.bg_fill = Color32::from_rgb(0x5A, 0x4A, 0x2A);
        v.selection.stroke = Stroke::new(1.0, GOLD);
        v.hyperlink_color = GOLD;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, HAIRLINE);
        v.widgets.inactive.weak_bg_fill = RAISED;
        v.widgets.inactive.bg_fill = RAISED;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x33, 0x41, 0x56);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x3B, 0x4A, 0x61);
    });
}

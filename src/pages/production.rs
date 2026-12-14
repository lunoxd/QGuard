use eframe::egui::{self, Align, Layout, RichText, Ui};

use crate::sim::{SHIFT, Sim, Stock};
use crate::theme::{self, Level, GOLD, MUTED, TEXT};

#[derive(Default)]
pub struct State {
    pub problems_only: bool,
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::heading(ui, "Production", &format!("QPU-24 line · {SHIFT}"));

    flow(ui, sim);
    ui.add_space(22.0);

    let gap = 20.0;
    let left_w = ((ui.available_width() - gap) * 0.57).floor();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            materials(ui, sim, state);
        });
        ui.add_space(gap);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 0.0),
            Layout::top_down(Align::Min),
            |ui| staff(ui, sim),
        );
    });
}

/// Units at each stage of the line, ending in QPUs that passed test today.
fn flow(ui: &mut Ui, sim: &Sim) {
    let p = &sim.production;
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section(ui, "Production quantity");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} failed test today", p.failed)).color(MUTED),
                );
            });
        });
        ui.add_space(4.0);

        let n = p.stages.len() + 1;
        let arrow_w = 26.0;
        let w = ((ui.available_width() - arrow_w * (n - 1) as f32) / n as f32).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for s in &p.stages {
                ui.allocate_ui_with_layout(egui::vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.label(RichText::new(s.count.to_string()).size(30.0).strong().color(TEXT));
                    ui.label(RichText::new(s.name).strong());
                    ui.label(RichText::new(s.detail).small().color(MUTED));
                });
                ui.allocate_ui_with_layout(egui::vec2(arrow_w, 40.0), Layout::top_down(Align::Center), |ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new("›").size(22.0).color(MUTED));
                });
            }
            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(p.passed.to_string()).size(30.0).strong().color(GOLD));
                    ui.label(RichText::new(format!("/ {}", p.target)).size(18.0).color(MUTED));
                });
                ui.label(RichText::new("Passed test").strong());
                let frac = (p.passed as f32 / p.target as f32).min(1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(w - 12.0)
                        .desired_height(6.0)
                        .fill(GOLD),
                );
                ui.label(RichText::new("against today's target").small().color(MUTED));
            });
        });
    });
}

fn materials(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section(ui, "Raw materials");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut state.problems_only, "Only show problems");
            });
        });

        // Summary: how many items in each stock state.
        ui.horizontal_wrapped(|ui| {
            for stock in [Stock::Out, Stock::Short, Stock::Low, Stock::Available] {
                let n = sim.materials.iter().filter(|m| m.stock() == stock).count();
                theme::status(ui, stock.level(), &format!("{n} {}", stock.label().to_lowercase()));
                ui.add_space(8.0);
            }
        });
        ui.add_space(10.0);

        let mut rows: Vec<_> = sim
            .materials
            .iter()
            .filter(|m| !state.problems_only || m.stock() != Stock::Available)
            .collect();
        rows.sort_by_key(|m| m.stock());

        egui::Grid::new("materials")
            .striped(true)
            .num_columns(5)
            .spacing([16.0, 9.0])
            .show(ui, |ui| {
                for h in ["Material", "On hand", "Plan needs", "Status", "Next delivery"] {
                    ui.label(RichText::new(h).small().color(MUTED));
                }
                ui.end_row();
                for m in rows {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(m.name);
                        ui.label(RichText::new(m.spec).small().color(MUTED));
                    });
                    ui.label(format!("{} {}", fmt_qty(m.on_hand), m.unit));
                    ui.label(format!("{} {}", fmt_qty(m.needed), m.unit));
                    theme::status(ui, m.stock().level(), m.stock().label());
                    ui.label(m.next_delivery.unwrap_or("—"));
                    ui.end_row();
                }
            });
        if state.problems_only && sim.materials.iter().all(|m| m.stock() == Stock::Available) {
            ui.label(RichText::new("Every material is available for today's plan.").color(MUTED));
        }
    });
}

fn staff(ui: &mut Ui, sim: &Sim) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let on_site = sim.staff.iter().filter(|s| s.attendance.on_site()).count();
        ui.horizontal(|ui| {
            theme::section(ui, "Staff attendance");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{on_site} of {} on site", sim.staff.len())).color(MUTED),
                );
            });
        });

        // Coverage: people on site per area against the minimum needed.
        egui::Grid::new("coverage").num_columns(4).spacing([14.0, 6.0]).show(ui, |ui| {
            for (i, c) in sim.coverage.iter().enumerate() {
                let have = sim
                    .staff
                    .iter()
                    .filter(|s| s.area == c.area && s.attendance.on_site())
                    .count();
                let level = if have >= c.required {
                    Level::Good
                } else if have == 0 {
                    Level::Critical
                } else {
                    Level::Warning
                };
                theme::status(ui, level, &format!("{} {have}/{}", c.area, c.required));
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(12.0);

        egui::Grid::new("staff")
            .striped(true)
            .num_columns(3)
            .spacing([14.0, 9.0])
            .show(ui, |ui| {
                for h in ["Name", "Status", "Checked in"] {
                    ui.label(RichText::new(h).small().color(MUTED));
                }
                ui.end_row();
                for s in &sim.staff {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(s.name);
                        ui.label(RichText::new(format!("{} · {}", s.role, s.area)).small().color(MUTED));
                    });
                    theme::status(ui, s.attendance.level(), s.attendance.label());
                    ui.label(s.check_in.unwrap_or("—"));
                    ui.end_row();
                }
            });
    });
}

fn fmt_qty(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

use eframe::egui::{Align, Layout, RichText, Ui};

use crate::sim::{Sim, Stock, Verdict};
use crate::theme::{self, medium, secondary, Level, INK};

#[derive(Default)]
pub struct State {
    all_materials: bool,
    all_people: bool,
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::title(ui, "Line");

    let p = &sim.production;
    let in_test = sim.qpus.iter().filter(|q| q.verdict == Verdict::Testing).count();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 64.0;
        theme::figure(ui, &format!("{}/{}", p.passed, p.target), "passed today", INK);
        theme::figure(ui, &in_test.to_string(), "in test", INK);
        theme::figure(ui, &p.failed.to_string(), "failed today", if p.failed > 0 { theme::CRITICAL } else { INK });
        for s in p.stages.iter().filter(|s| s.name != "Cryo test") {
            theme::figure(ui, &s.count.to_string(), &s.name.to_lowercase(), INK);
        }
    });
    ui.add_space(32.0);

    // ---- Materials: problems first, the rest on request.
    let mut issues: Vec<_> = sim.materials.iter().filter(|m| m.stock() != Stock::Available).collect();
    issues.sort_by_key(|m| m.stock());
    let ok = sim.materials.len() - issues.len();
    theme::section(ui, "Materials");
    for m in &issues {
        let stock = m.stock();
        theme::row(ui, stock.level(), false, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(m.name).family(medium()).size(20.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let w = match stock {
                        Stock::Out => "Out",
                        Stock::Short => "Short",
                        Stock::Low => "Low",
                        Stock::Available => "OK",
                    };
                    theme::word(ui, stock.level(), w);
                });
            });
            let delivery = m.next_delivery.map(|d| format!(" · delivery {d}")).unwrap_or_else(|| " · no delivery booked".into());
            ui.label(secondary(format!("{} {u} on hand, plan needs {} {u}{delivery}", qty(m.on_hand), qty(m.needed), u = m.unit)));
        });
    }
    ui.horizontal(|ui| {
        ui.label(secondary(format!("{ok} other materials available.")));
        let t = if state.all_materials { "Hide" } else { "Show all" };
        if ui.link(t).clicked() {
            state.all_materials = !state.all_materials;
        }
    });
    if state.all_materials {
        for m in sim.materials.iter().filter(|m| m.stock() == Stock::Available) {
            ui.horizontal(|ui| {
                ui.label(m.name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(secondary(format!("{} {}", qty(m.on_hand), m.unit)));
                });
            });
        }
    }
    ui.add_space(32.0);

    // ---- People: understaffed areas and who is away.
    let on_site = sim.staff.iter().filter(|s| s.attendance.on_site()).count();
    ui.horizontal(|ui| {
        theme::section(ui, "People");
        ui.label(RichText::new(format!("{on_site} of {} on site", sim.staff.len())).size(20.0));
    });
    for c in &sim.coverage {
        let have = sim.staff.iter().filter(|s| s.area == c.area && s.attendance.on_site()).count();
        if have >= c.required {
            continue;
        }
        let level = if have == 0 { Level::Critical } else { Level::Warning };
        theme::row(ui, level, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(c.area).family(medium()).size(20.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::word(ui, level, &format!("{have} of {} needed", c.required));
                });
            });
            let away: Vec<_> = sim
                .staff
                .iter()
                .filter(|s| s.area == c.area && !s.attendance.on_site())
                .map(|s| format!("{} ({})", s.name, s.attendance.label().to_lowercase()))
                .collect();
            ui.label(secondary(format!("Away: {}", away.join(", "))));
        });
    }
    let late: Vec<_> = sim.staff.iter().filter(|s| s.attendance == crate::sim::Attendance::Late).collect();
    if !late.is_empty() {
        let names: Vec<_> = late.iter().map(|s| format!("{} ({})", s.name, s.check_in.unwrap_or("?"))).collect();
        ui.label(secondary(format!("Late: {}", names.join(", "))));
    }
    let t = if state.all_people { "Hide people" } else { "Show everyone" };
    if ui.link(t).clicked() {
        state.all_people = !state.all_people;
    }
    if state.all_people {
        ui.add_space(6.0);
        for s in &sim.staff {
            ui.horizontal(|ui| {
                ui.label(s.name);
                ui.label(secondary(s.role));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::word(ui, s.attendance.level(), s.attendance.label());
                });
            });
        }
    }
}

fn qty(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

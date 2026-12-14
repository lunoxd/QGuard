use eframe::egui::{Align, Layout, Ui};

use crate::sim::{Sim, Stock, Verdict};
use crate::theme::{self, INK, Level, secondary};

#[derive(Default)]
pub struct State {
    all_materials: bool,
    all_people: bool,
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::title(ui, "Production today");

    let p = &sim.production;
    let in_test = sim.qpus.iter().filter(|q| q.verdict == Verdict::Testing).count();
    let stage_labels: Vec<String> = p.stages.iter().filter(|s| s.name != "Cryo test").map(|s| s.name.to_lowercase()).collect();
    let mut items = vec![
        (format!("{}/{}", p.passed, p.target), "passed today", INK),
        (in_test.to_string(), "in test", INK),
        (p.failed.to_string(), "failed today", if p.failed > 0 { theme::CRITICAL } else { INK }),
    ];
    theme::figures(ui, &items);
    items.clear();
    ui.collapsing("Units by stage", |ui| {
        for (s, label) in p.stages.iter().filter(|s| s.name != "Cryo test").zip(stage_labels.iter()) {
            items.push((s.count.to_string(), label.as_str(), INK));
        }
        theme::figures(ui, &items);
    });
    ui.add_space(10.0);

    // ---- Materials: problems first, the rest on request.
    let mut issues: Vec<_> = sim.materials.iter().filter(|m| m.stock() != Stock::Available).collect();
    issues.sort_by_key(|m| m.stock());
    let ok = sim.materials.len() - issues.len();
    ui.collapsing(format!("Material alerts ({})", issues.len()), |ui| {
        for m in &issues {
            let stock = m.stock();
            theme::row(ui, stock.level(), false, |ui| {
                let w = match stock {
                    Stock::Out => "Out",
                    Stock::Short => "Short",
                    Stock::Low => "Low",
                    Stock::Available => "OK",
                };
                theme::row_head(ui, m.name, 18.0, stock.level(), w);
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
    });
    ui.add_space(10.0);

    // ---- People: understaffed areas and who is away.
    let on_site = sim.staff.iter().filter(|s| s.attendance.on_site()).count();
    ui.collapsing(format!("Staffing · {on_site} of {} on site", sim.staff.len()), |ui| {
        for c in &sim.coverage {
            let have = sim.staff.iter().filter(|s| s.area == c.area && s.attendance.on_site()).count();
            if have >= c.required {
                continue;
            }
            let level = if have == 0 { Level::Critical } else { Level::Warning };
            theme::row(ui, level, false, |ui| {
                theme::row_head(ui, c.area, 18.0, level, &format!("{have} of {} needed", c.required));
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(s.name);
                    ui.label(secondary(s.role));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        theme::word(ui, s.attendance.level(), s.attendance.label());
                    });
                });
            }
        }
    });
}

fn qty(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

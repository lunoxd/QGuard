use super::{layers, machine_map};
use crate::ai::{Analyst, CardKind, Source};
use crate::findings::{self, Finding};
use crate::sim::{Metric, Sim};
use crate::theme::{self, LINE, Level, SECONDARY, medium, secondary};
use eframe::egui::{self, RichText, Sense, Ui};

pub enum Action {
    None,
    Analyse,
    Open(usize, String),
}
#[derive(Default)]
pub struct State {
    open: Option<String>,
}

fn sensor<'a>(f: &Finding, sim: &'a Sim) -> Option<&'a Metric> {
    let (id, label) = f.metric_ref.as_ref()?.split_once('/')?;
    sim.machines.iter().find(|m| m.id == id)?.metric(label)
}

fn eta(f: &Finding, sim: &Sim) -> Option<f64> {
    if !f.key.starts_with("watch:") {
        return None;
    }
    sensor(f, sim)?.minutes_to_limit().filter(|v| *v <= findings::WATCH_MINUTES)
}

pub(super) fn headline(f: &Finding, sim: &Sim) -> String {
    if let Some(x) = sensor(f, sim) {
        let label = match x.label {
            "Cooling water out" => "Cooling water temperature",
            "Mixing chamber" => "Chamber temperature",
            "Median T1" => "Qubit lifetime",
            "Readout SNR" => "Signal quality",
            "TWPA gain" => "Amplifier gain",
            _ => x.label,
        };
        if let Some(minutes) = eta(f, sim) {
            let (direction, limit) = if x.slope_per_min(180) > 0. { ("rise above", x.hi) } else { ("fall below", x.lo) };
            return format!("{label} may {direction} {} in about {:.0} min", x.fmt(limit), minutes.max(1.));
        }
        if f.watch {
            return format!("{label} is close to its limit");
        }
        let (direction, limit) = if x.value > x.hi { ("above", x.hi) } else { ("below", x.lo) };
        return format!("{label} is {} · {direction} {}", x.fmt(x.value), x.fmt(limit));
    }
    if let Some(name) = f.key.strip_prefix("material:") {
        if let Some(m) = sim.materials.iter().find(|m| m.name == name) {
            if f.watch {
                return format!("{name} · low stock");
            }
            return format!("{name} · short by {} {}", m.needed - m.on_hand, m.unit);
        }
    }
    if let Some(area) = f.key.strip_prefix("staff:") {
        return format!("{area} needs more staff");
    }
    if let Some(id) = f.key.strip_prefix("qpu:") {
        return format!("{id} failed testing");
    }
    f.text.clone()
}

pub fn show(ui: &mut Ui, sim: &Sim, analyst: &Analyst, state: &mut State) -> Action {
    let mut action = Action::None;
    let facts = findings::detect(sim);
    if !facts.iter().any(|f| f.level >= Level::Warning) {
        theme::word(ui, Level::Good, "All plant checks passed");
        ui.label(secondary("Plant checks run separately from scenarios."));
        return action;
    }
    theme::section(ui, "Plant alerts");
    let active: Vec<_> = facts.iter().filter(|f| !f.watch && f.level >= Level::Warning).collect();
    let mut predicted: Vec<_> = facts.iter().filter(|f| eta(f, sim).is_some()).collect();
    predicted.sort_by(|a, b| eta(a, sim).partial_cmp(&eta(b, sim)).unwrap_or(std::cmp::Ordering::Equal));
    let near: Vec<_> = facts.iter().filter(|f| f.watch && eta(f, sim).is_none()).collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(secondary("AI reviews the reading patterns whenever the alerts change."));
        if analyst.busy() {
            ui.spinner();
            ui.label(secondary("Checking with AI…"));
        } else if ui.small_button("Refresh AI advice").clicked() {
            action = Action::Analyse;
        }
    });
    if let Some(a) = &analyst.current {
        if let Source::Rules { reason } = &a.source {
            ui.collapsing("Local checks only", |ui| {
                ui.label(secondary(reason));
            });
        } else if a.problem_set != findings::problem_set(&facts) {
            ui.label(secondary("Readings have changed since the last AI check."));
        }
    }
    ui.add_space(8.);
    let mut group = |ui: &mut Ui, title: &str, items: &[&Finding]| {
        theme::section(ui, &format!("{title} ({})", items.len()));
        if items.is_empty() {
            ui.label(secondary("None right now."));
        }
        let mut row = |ui: &mut Ui, f: &Finding| {
            let open = state.open.as_deref() == Some(&f.key);
            let location = layers::label(f);
            let mut what = location;
            if f.metric_ref.is_some() {
                what.push_str(&format!("  /  {} {}", machine_map::name(&f.equipment), f.equipment));
            }
            let response = theme::row(ui, f.level, open, |ui| {
                ui.label(RichText::new(what).size(14.).family(medium()).color(f.level.color()));
                ui.label(RichText::new(headline(f, sim)).size(17.).family(medium()));
                ui.label(secondary(if open { "Hide details" } else { "Show details" }).size(14.));
            });
            if response.clicked() {
                state.open = if open { None } else { Some(f.key.clone()) };
            }
            if open {
                ui.push_id(&f.key, |ui| {
                    if let Some(x) = sensor(f, sim) {
                        ui.label(format!("Now {} · Normal {} to {}", x.fmt(x.value), x.fmt(x.lo), x.fmt(x.hi)));
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.), Sense::hover());
                        sparkline(&ui.painter_at(rect), rect, x);
                        ui.label(secondary("Last 10 minutes"));
                    } else {
                        ui.label(&f.text);
                    }
                    if let Some(a) = analyst.current.as_ref().filter(|a| matches!(a.source, Source::Ai)) {
                        if let Some(c) = a.cards.iter().find(|c| {
                            (c.kind == CardKind::Watch) == f.watch
                                && (c.keys.contains(&f.key) || f.metric_ref.as_ref().is_some_and(|r| c.metrics.contains(r)))
                        }) {
                            ui.label(secondary(format!("AI advice · {}", a.made_at)));
                            ui.label(&c.explanation);
                            if !c.pattern.is_empty() {
                                ui.label(secondary(format!("Pattern · {}", c.pattern)));
                            }
                            if !c.prediction.is_empty() {
                                ui.label(RichText::new(format!("AI prediction · {}", c.prediction)).color(Level::Warning.color()));
                            }
                            for step in &c.actions {
                                ui.label(format!("• {step}"));
                            }
                            if !c.owner.is_empty() {
                                ui.label(secondary(&c.owner));
                            }
                        }
                    }
                    for i in layers::affected(f) {
                        if ui.link(format!("Open Layer {} · {}", i + 1, layers::LAYERS[i].name)).clicked() {
                            action = Action::Open(i, f.equipment.clone());
                        }
                    }
                });
                ui.add_space(10.);
            }
        };
        for f in items.iter().take(3) {
            row(ui, f);
        }
        if items.len() > 3 {
            egui::CollapsingHeader::new(format!("{} more", items.len() - 3)).id_salt(title).show(ui, |ui| {
                for f in items.iter().skip(3) {
                    row(ui, f);
                }
            });
        }
    };
    // Keep the same reading order when the window narrows.
    if ui.available_width() >= 820. {
        ui.columns(2, |cols| {
            group(&mut cols[0], "Predicted problems", &predicted);
            group(&mut cols[1], "Current problems", &active);
        });
    } else {
        group(ui, "Predicted problems", &predicted);
        ui.add_space(10.);
        group(ui, "Current problems", &active);
    }
    if !near.is_empty() {
        ui.collapsing(format!("Low stock and readings near a limit ({})", near.len()), |ui| group(ui, "Keep an eye on", &near));
    }
    action
}

/// Last ten minutes of a reading, with its normal range shaded.
pub fn sparkline(p: &egui::Painter, rect: egui::Rect, metric: &Metric) {
    let h = &metric.history;
    if h.len() < 2 {
        return;
    }
    let (mut lo, mut hi) = (metric.lo, metric.hi);
    for [_, v] in h {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let (t0, t1) = (h.front().unwrap()[0], h.back().unwrap()[0]);
    let pos = |t: f64, v: f64| {
        egui::pos2(
            rect.left() + ((t - t0) / (t1 - t0)) as f32 * rect.width(),
            rect.bottom() - ((v - lo) / (hi - lo).max(1e-9)) as f32 * rect.height(),
        )
    };
    let band =
        egui::Rect::from_min_max(egui::pos2(rect.left(), pos(t0, metric.hi).y), egui::pos2(rect.right(), pos(t0, metric.lo).y));
    p.rect_filled(band, 2, egui::Color32::from_rgb(0xE6, 0xEA, 0xEF));
    p.line_segment([egui::pos2(rect.left(), rect.bottom()), rect.right_bottom()], egui::Stroke::new(1.0, LINE));
    let color = if metric.level() == Level::Good { SECONDARY } else { metric.level().color() };
    p.add(egui::Shape::line(h.iter().map(|[t, v]| pos(*t, *v)).collect(), egui::Stroke::new(2.0, color)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prediction_and_breach_link_to_same_machine() {
        let mut sim = Sim::new();
        for is_prediction in [true, false] {
            let facts = findings::detect(&sim);
            let alert = facts.iter().find(|f| f.metric_ref.as_deref() == Some("CMP-02/Cooling water out")).unwrap();
            assert_eq!(eta(alert, &sim).is_some(), is_prediction);
            assert_eq!(headline(alert, &sim).contains("may"), is_prediction);
            assert_eq!(layers::label(alert), "Layer 4 · Cooling");
            assert_eq!(layers::affected(alert), [3]);
            for _ in 0..600 {
                sim.step();
            }
        }
    }

    #[test]
    fn stock_and_failed_tests_have_locations() {
        let facts = findings::detect(&Sim::new());
        let wire = facts.iter().find(|f| f.key == "material:Indium bump-bond wire").unwrap();
        assert_eq!(layers::affected(wire), [2]);
        let failed = facts.iter().find(|f| f.key.starts_with("qpu:")).unwrap();
        assert_eq!(layers::affected(failed), [4]);
    }
}

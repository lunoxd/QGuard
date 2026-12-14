use eframe::egui::{self, Align, Layout, RichText, Sense, Ui};

use crate::ai::{Analyst, Card, CardKind, Source};
use crate::findings;
use crate::sim::{Metric, Sim};
use crate::theme::{self, medium, secondary, Level, INK, LINE, SECONDARY};

pub enum Action {
    None,
    Analyse,
}

#[derive(Default)]
pub struct State {
    open: Option<String>,
}

pub fn show(ui: &mut Ui, sim: &Sim, analyst: &Analyst, state: &mut State) -> Action {
    let mut action = Action::None;

    ui.horizontal(|ui| {
        theme::title(ui, "Now");
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if analyst.busy() {
                ui.spinner();
                ui.label(secondary("Checking…"));
            } else if ui.button("Check again").clicked() {
                action = Action::Analyse;
            }
            if let Some(a) = &analyst.current {
                ui.label(secondary(format!("Checked {}", a.made_at)));
            }
        });
    });

    let found = findings::detect(sim);
    let problems_now = found.iter().filter(|f| !f.watch && f.level >= Level::Warning).count();
    let warnings_now = found.iter().filter(|f| f.watch).count();
    let p = &sim.production;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 64.0;
        let c = if problems_now > 0 { theme::CRITICAL } else { theme::GOOD };
        theme::figure(ui, &problems_now.to_string(), "problems", c);
        theme::figure(ui, &warnings_now.to_string(), "early warnings", if warnings_now > 0 { theme::WARNING } else { INK });
        theme::figure(ui, &format!("{}/{}", p.passed, p.target), "QPUs passed today", INK);
    });
    ui.add_space(28.0);

    let Some(analysis) = &analyst.current else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(secondary("Checking the line…"));
        });
        return action;
    };
    if let Source::Rules { reason } = &analysis.source {
        ui.label(secondary(format!("AI unavailable ({reason}). Showing basic checks.")));
        ui.add_space(8.0);
    }
    if findings::problem_set(&found) != analysis.problem_set && !analyst.busy() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Something changed since the last check.").family(medium()));
            if ui.link("Check again").clicked() {
                action = Action::Analyse;
            }
        });
        ui.add_space(8.0);
    }

    let problems: Vec<_> = analysis.cards.iter().filter(|c| c.kind == CardKind::Problem).collect();
    let watches: Vec<_> = analysis.cards.iter().filter(|c| c.kind == CardKind::Watch).collect();

    theme::section(ui, "Problems");
    if problems.is_empty() {
        ui.label(secondary("None. Everything is in range."));
    }
    for c in problems {
        problem_row(ui, sim, c, state);
    }

    if !watches.is_empty() {
        ui.add_space(20.0);
        theme::section(ui, "Early warnings");
        for c in watches {
            problem_row(ui, sim, c, state);
        }
    }
    action
}

fn problem_row(ui: &mut Ui, sim: &Sim, c: &Card, state: &mut State) {
    let open = state.open.as_deref() == Some(c.title.as_str());
    let resp = theme::row(ui, c.level, open, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&c.title).family(medium()).size(21.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let w = match c.level {
                    Level::Critical => "Critical",
                    Level::Serious => "Serious",
                    _ if c.kind == CardKind::Watch => "Watch",
                    _ => "Warning",
                };
                theme::word(ui, c.level, w);
            });
        });
        if let Some(step) = c.actions.first() {
            ui.label(step);
        } else if !c.explanation.is_empty() {
            ui.label(&c.explanation);
        }
        if !c.owner.is_empty() {
            ui.label(secondary(&c.owner));
        }
        if open {
            ui.add_space(10.0);
            if !c.explanation.is_empty() && !c.actions.is_empty() {
                ui.label(&c.explanation);
            }
            for (n, a) in c.actions.iter().enumerate().skip(1) {
                ui.label(format!("{}. {a}", n + 1));
            }
            if !c.metrics.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    let w = ((ui.available_width() - 24.0 * (c.metrics.len() - 1) as f32) / c.metrics.len() as f32).min(360.0);
                    for r in &c.metrics {
                        ui.allocate_ui_with_layout(egui::vec2(w, 0.0), Layout::top_down(Align::Min), |ui| mini_chart(ui, sim, r));
                    }
                });
            }
        }
    });
    if resp.clicked() {
        state.open = if open { None } else { Some(c.title.clone()) };
    }
}

fn mini_chart(ui: &mut Ui, sim: &Sim, r: &str) {
    let Some((mid, label)) = r.split_once('/') else { return };
    let Some(m) = sim.machines.iter().find(|m| m.id == mid).and_then(|m| m.metric(label)) else { return };
    ui.label(secondary(format!("{mid} {label}")));
    ui.label(RichText::new(m.fmt(m.value)).family(medium()).size(22.0).color(m.level().color()));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), Sense::hover());
    sparkline(&ui.painter_at(rect), rect, m);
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
    let band = egui::Rect::from_min_max(egui::pos2(rect.left(), pos(t0, metric.hi).y), egui::pos2(rect.right(), pos(t0, metric.lo).y));
    p.rect_filled(band, 2, egui::Color32::from_rgb(0xE6, 0xEA, 0xEF));
    p.line_segment([egui::pos2(rect.left(), rect.bottom()), rect.right_bottom()], egui::Stroke::new(1.0, LINE));
    let color = if metric.level() == Level::Good { SECONDARY } else { metric.level().color() };
    p.add(egui::Shape::line(h.iter().map(|[t, v]| pos(*t, *v)).collect(), egui::Stroke::new(2.0, color)));
}

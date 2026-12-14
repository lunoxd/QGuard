use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, Ui};

use crate::ai::{Analyst, Card, CardKind, Source};
use crate::findings;
use crate::pages::machines::sparkline;
use crate::sim::{Component, MachineState, Sim};
use crate::theme::{self, Level, GOLD, HAIRLINE, MUTED, PANEL, RAISED, TEXT};

/// What the Overview asks the app to do after drawing.
pub enum Action {
    None,
    Analyse,
    OpenMachine(usize),
}

pub fn show(ui: &mut Ui, sim: &Sim, analyst: &Analyst, model: Option<&str>) -> Action {
    let mut action = Action::None;
    theme::heading(ui, "Overview", "What needs attention on the QPU line right now");

    if let Some(i) = component_strip(ui, sim) {
        action = Action::OpenMachine(i);
    }
    ui.add_space(22.0);

    // Header: title, when and how the analysis was made, and the rerun button.
    ui.horizontal(|ui| {
        theme::section(ui, "Current problems");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if analyst.busy() { "Analysing…" } else { "Analyse again" };
            if ui.add_enabled(!analyst.busy(), egui::Button::new(label)).clicked() {
                action = Action::Analyse;
            }
            if analyst.busy() {
                ui.spinner();
            }
            if let Some(a) = &analyst.current {
                let by = match &a.source {
                    Source::Ai { model } => format!("Analysed at {} by {model}", a.made_at),
                    Source::Rules { .. } => format!("Built-in rules at {}", a.made_at),
                };
                ui.label(RichText::new(by).color(MUTED));
            }
        });
    });

    let Some(analysis) = &analyst.current else {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new(format!(
                    "Reading the line and asking {} what the problems mean…",
                    model.unwrap_or("the AI")
                ))
                .color(MUTED),
            );
        });
        return action;
    };

    if let Source::Rules { reason } = &analysis.source {
        theme::status(
            ui,
            Level::Warning,
            &format!("AI analysis unavailable: {reason}. Showing the built-in rule results instead."),
        );
    }
    let now = findings::problem_set(&findings::detect(sim));
    if now != analysis.problem_set && !analyst.busy() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").color(GOLD));
            ui.label(RichText::new("The problems have changed since this analysis.").color(TEXT));
            if ui.link("Analyse again").clicked() {
                action = Action::Analyse;
            }
        });
    }
    ui.add_space(6.0);
    if !analysis.headline.is_empty() {
        ui.label(RichText::new(&analysis.headline).size(19.0).color(TEXT));
        ui.add_space(12.0);
    }

    let problems: Vec<_> = analysis.cards.iter().filter(|c| c.kind == CardKind::Problem).collect();
    let watches: Vec<_> = analysis.cards.iter().filter(|c| c.kind == CardKind::Watch).collect();
    if problems.is_empty() {
        ui.label(RichText::new("No problems right now. Every reading is in range.").color(MUTED));
    }
    for (i, c) in problems.iter().enumerate() {
        problem_card(ui, sim, c, i);
        ui.add_space(14.0);
    }

    if !watches.is_empty() {
        ui.add_space(10.0);
        theme::section(ui, "Early warnings");
        ui.label(
            RichText::new("Still in range, but trending toward a limit.").color(MUTED),
        );
        ui.add_space(6.0);
        for (i, c) in watches.iter().enumerate() {
            watch_card(ui, sim, c, i);
            ui.add_space(10.0);
        }
    }
    action
}

/// The five components of the test stack, plus fab equipment: worst state of each.
fn component_strip(ui: &mut Ui, sim: &Sim) -> Option<usize> {
    let mut kinds = Component::STACK.to_vec();
    kinds.push(Component::Fab);
    let gap = 12.0;
    let w = ((ui.available_width() - gap * (kinds.len() - 1) as f32) / kinds.len() as f32).floor();
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for kind in kinds {
            let members: Vec<usize> =
                (0..sim.machines.len()).filter(|&i| sim.machines[i].component == kind).collect();
            // Worst machine first; maintenance counts below a real problem.
            let rank = |s: MachineState| match s {
                MachineState::Fault => 3,
                MachineState::Warning => 2,
                MachineState::Maintenance => 1,
                MachineState::Running => 0,
            };
            let worst = members.iter().copied().max_by_key(|&i| rank(sim.machines[i].state()));
            let Some(worst) = worst else { continue };
            let wm = &sim.machines[worst];
            let state = wm.state();
            let bad: Vec<&str> = members
                .iter()
                .map(|&i| &sim.machines[i])
                .filter(|m| matches!(m.state(), MachineState::Fault | MachineState::Warning))
                .map(|m| m.id)
                .collect();
            let detail = if bad.is_empty() {
                format!("{} units, all in range", members.len())
            } else {
                format!("{} {}", bad.join(", "), if bad.len() == 1 { "needs attention" } else { "need attention" })
            };

            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 92.0), Sense::click());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 10, if resp.hovered() { RAISED } else { PANEL });
            p.rect_stroke(rect, 10, Stroke::new(1.0, HAIRLINE), egui::StrokeKind::Inside);
            let pad = 12.0;
            let font = |s| egui::FontId::proportional(s);
            let top = rect.left_top() + egui::vec2(pad, pad);
            let level = if bad.is_empty() { Level::Good } else { state.level() };
            p.text(top, egui::Align2::LEFT_TOP, level.icon(), font(14.0), level.color());
            p.text(top + egui::vec2(20.0, 0.0), egui::Align2::LEFT_TOP, kind.name(), font(13.5), TEXT);
            let word = if bad.is_empty() { "In range" } else { state.label() };
            p.text(top + egui::vec2(0.0, 26.0), egui::Align2::LEFT_TOP, word, font(17.0), TEXT);
            let galley = p.layout(detail, font(12.0), MUTED, w - 2.0 * pad);
            p.galley(top + egui::vec2(0.0, 50.0), galley, MUTED);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(worst);
            }
        }
    });
    clicked
}

fn chip_line(ui: &mut Ui, c: &Card) {
    let mut parts = Vec::new();
    if !c.component.is_empty() {
        parts.push(c.component.clone());
    }
    if !c.equipment.is_empty() {
        parts.push(c.equipment.join(", "));
    }
    if !parts.is_empty() {
        ui.label(RichText::new(parts.join(" · ")).color(MUTED));
    }
}

fn problem_card(ui: &mut Ui, sim: &Sim, c: &Card, i: usize) {
    let frame = theme::card().stroke(Stroke::new(1.0, HAIRLINE));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let has_charts = !c.metrics.is_empty();
        let gap = 24.0;
        let text_w = if has_charts {
            ((ui.available_width() - gap) * 0.6).floor()
        } else {
            ui.available_width()
        };
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(c.level.icon()).size(17.0).color(c.level.color()));
                    ui.label(RichText::new(&c.title).size(18.0).strong().color(TEXT));
                });
                chip_line(ui, c);
                ui.add_space(6.0);
                if !c.explanation.is_empty() {
                    ui.label(&c.explanation);
                }
                if !c.failure_mode.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Likely failure mode").color(MUTED));
                        ui.label(RichText::new(&c.failure_mode).color(GOLD));
                    });
                }
                if !c.evidence.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Evidence").strong());
                    for e in &c.evidence {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("–").color(MUTED));
                            ui.label(e);
                        });
                    }
                }
                if !c.impact.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Impact").strong());
                    ui.label(&c.impact);
                }
                if !c.actions.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Next steps").strong());
                    for (n, a) in c.actions.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{}.", n + 1)).color(MUTED));
                            ui.label(a);
                        });
                    }
                }
                if !c.owner.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Owner").color(MUTED));
                        ui.label(&c.owner);
                    });
                }
            });
            if has_charts {
                ui.add_space(gap);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        for (k, r) in c.metrics.iter().enumerate() {
                            metric_chart(ui, sim, r, 74.0, ("p", i, k));
                            ui.add_space(10.0);
                        }
                    },
                );
            }
        });
    });
}

fn watch_card(ui: &mut Ui, sim: &Sim, c: &Card, i: usize) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let gap = 24.0;
        let text_w = ((ui.available_width() - gap) * 0.6).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(Level::Warning.icon()).color(Level::Warning.color()));
                    ui.label(RichText::new(&c.title).size(16.0).strong().color(TEXT));
                });
                chip_line(ui, c);
                if !c.explanation.is_empty() {
                    ui.label(&c.explanation);
                }
                if let Some(a) = c.actions.first() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Next step").color(MUTED));
                        ui.label(a);
                    });
                }
            });
            ui.add_space(gap);
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                if let Some(r) = c.metrics.first() {
                    metric_chart(ui, sim, r, 56.0, ("w", i, 0));
                }
            });
        });
    });
}

/// A live mini chart of one reading, by "MACHINE/Metric label" reference.
fn metric_chart(ui: &mut Ui, sim: &Sim, r: &str, height: f32, _id: (&str, usize, usize)) {
    let Some((mid, label)) = r.split_once('/') else { return };
    let Some(metric) = sim.machines.iter().find(|m| m.id == mid).and_then(|m| m.metric(label)) else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{mid} {label}")).small().color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let level = metric.level();
            ui.label(RichText::new(metric.fmt(metric.value)).color(TEXT));
            ui.label(RichText::new(level.icon()).small().color(level.color()));
        });
    });
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, 6, egui::Color32::from_rgb(0x1C, 0x25, 0x33));
    sparkline(&ui.painter_at(rect), rect.shrink2(egui::vec2(8.0, 8.0)), metric);
    resp.on_hover_text(format!(
        "Last 10 minutes. Shaded band: normal range {} to {}.",
        metric.fmt(metric.lo),
        metric.fmt(metric.hi)
    ));
}

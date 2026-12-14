use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, Ui};
use egui_plot::{Axis, HoverPosition, Line, Plot, PlotPoints, Span};

use crate::sim::{Machine, MachineState, Metric, Sim};
use crate::theme::{self, Level, GOLD, HAIRLINE, MUTED, PANEL, RAISED, TEXT};

#[derive(Default)]
pub struct State {
    pub selected: usize,
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::heading(ui, "Machines", "Live sensor readings across fab, back-end and cryo test");

    ui.horizontal_wrapped(|ui| {
        for st in [MachineState::Fault, MachineState::Warning, MachineState::Running, MachineState::Maintenance] {
            let n = sim.machines.iter().filter(|m| m.state() == st).count();
            theme::status(ui, st.level(), &format!("{n} {}", st.label().to_lowercase()));
            ui.add_space(8.0);
        }
    });
    ui.add_space(12.0);

    tiles(ui, sim, state);
}

fn tiles(ui: &mut Ui, sim: &Sim, state: &mut State) {
    let cols = 3;
    let gap = 14.0;
    let w = ((ui.available_width() - gap * (cols - 1) as f32) / cols as f32).floor();
    let h = 118.0;

    // Groups in the order they first appear: fab, then each test bench.
    let mut groups: Vec<&str> = Vec::new();
    for m in &sim.machines {
        if !groups.contains(&m.group) {
            groups.push(m.group);
        }
    }
    for group in groups {
        let members: Vec<usize> = (0..sim.machines.len()).filter(|&i| sim.machines[i].group == group).collect();
        ui.add_space(6.0);
        theme::section(ui, group);
        for row in members.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &idx in row {
                    if tile(ui, &sim.machines[idx], egui::vec2(w, h), idx == state.selected).clicked() {
                        state.selected = idx;
                    }
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
        // Detail of the selected machine sits right under its group.
        if members.contains(&state.selected) {
            detail(ui, &sim.machines[state.selected], sim.t);
            ui.add_space(gap);
        }
    }
}

fn tile(ui: &mut Ui, m: &Machine, size: egui::Vec2, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let fill = if resp.hovered() { RAISED } else { PANEL };
    let stroke = if selected { Stroke::new(2.0, GOLD) } else { Stroke::new(1.0, HAIRLINE) };
    p.rect_filled(rect, 10, fill);
    p.rect_stroke(rect, 10, stroke, egui::StrokeKind::Inside);

    let pad = 14.0;
    let font = |s: f32| egui::FontId::proportional(s);
    let state = m.state();
    p.text(rect.left_top() + egui::vec2(pad, pad), egui::Align2::LEFT_TOP, m.id, font(15.0), TEXT);
    p.text(rect.left_top() + egui::vec2(pad, pad + 20.0), egui::Align2::LEFT_TOP, m.name, font(12.5), MUTED);

    // Status: coloured icon + word, top right.
    let right = rect.right_top() + egui::vec2(-pad, pad);
    let label_rect = p.text(right, egui::Align2::RIGHT_TOP, state.label(), font(12.5), TEXT);
    p.text(
        egui::pos2(label_rect.left() - 6.0, right.y),
        egui::Align2::RIGHT_TOP,
        state.level().icon(),
        font(12.5),
        state.level().color(),
    );

    let metric = m.headline();
    let value_color = if metric.level() == Level::Good { TEXT } else { metric.level().color() };
    p.text(
        rect.left_bottom() + egui::vec2(pad, -pad - 16.0),
        egui::Align2::LEFT_BOTTOM,
        metric.fmt(metric.value),
        font(19.0),
        value_color,
    );
    p.text(
        rect.left_bottom() + egui::vec2(pad, -pad),
        egui::Align2::LEFT_BOTTOM,
        metric.label,
        font(12.0),
        MUTED,
    );

    // Sparkline of the headline metric, last ten minutes.
    let spark = egui::Rect::from_min_max(
        egui::pos2(rect.center().x + 10.0, rect.bottom() - pad - 40.0),
        egui::pos2(rect.right() - pad, rect.bottom() - pad),
    );
    sparkline(&p, spark, metric);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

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
    let to_pos = |t: f64, v: f64| {
        egui::pos2(
            rect.left() + ((t - t0) / (t1 - t0)) as f32 * rect.width(),
            rect.bottom() - ((v - lo) / (hi - lo).max(1e-9)) as f32 * rect.height(),
        )
    };
    // Normal range as a faint band.
    let band = egui::Rect::from_min_max(
        egui::pos2(rect.left(), to_pos(t0, metric.hi).y),
        egui::pos2(rect.right(), to_pos(t0, metric.lo).y),
    );
    p.rect_filled(band, 2, egui::Color32::from_white_alpha(10));
    let pts: Vec<_> = h.iter().map(|[t, v]| to_pos(*t, *v)).collect();
    let color = if metric.level() == Level::Good { MUTED } else { metric.level().color() };
    p.add(egui::Shape::line(pts, Stroke::new(1.5, color)));
}

pub fn detail(ui: &mut Ui, m: &Machine, now: f64) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section(ui, &format!("{} · {}", m.id, m.name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} {} today · {}", m.output_today, m.output_label, m.area))
                        .color(MUTED),
                );
            });
        });
        if m.maintenance {
            ui.label(
                RichText::new("Machine is in planned maintenance. Readings are idle values.")
                    .color(MUTED),
            );
        }
        ui.add_space(6.0);

        let cols = 2;
        let gap = 16.0;
        let w = ((ui.available_width() - gap) / cols as f32).floor();
        for (ri, row) in m.metrics.chunks(cols).enumerate() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (ci, metric) in row.iter().enumerate() {
                    ui.allocate_ui_with_layout(egui::vec2(w, 0.0), Layout::top_down(Align::Min), |ui| {
                        metric_chart(ui, m.id, ri * cols + ci, metric, now);
                    });
                }
            });
            ui.add_space(10.0);
        }
    });
}

fn metric_chart(ui: &mut Ui, machine: &str, idx: usize, metric: &Metric, now: f64) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(metric.label).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let level = metric.level();
            let word = match level {
                Level::Good => "In range",
                Level::Critical => "Far out of range",
                _ => "Out of range",
            };
            theme::status(ui, level, &format!("{} · {word}", metric.fmt(metric.value)));
        });
    });
    ui.label(
        RichText::new(format!(
            "Normal {} to {}",
            metric.fmt(metric.lo),
            metric.fmt(metric.hi)
        ))
        .small()
        .color(MUTED),
    );

    let pts: Vec<[f64; 2]> = metric
        .history
        .iter()
        .map(|[t, v]| [(t - now) / 60.0, *v])
        .collect();
    let color = if metric.level() == Level::Good { GOLD } else { metric.level().color() };
    let unit = metric.unit;
    let decimals = metric.decimals;
    Plot::new(("metric", machine, idx))
        .height(150.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .show_background(false)
        .include_y(metric.lo)
        .include_y(metric.hi)
        .x_axis_formatter(|mark, _| format!("{:.0} min", mark.value))
        .y_axis_formatter(move |mark, _| format!("{:.*}", decimals, mark.value))
        .label_formatter(move |hover| match hover {
            HoverPosition::NearDataPoint { position: p, .. } => {
                Some(format!("{:.*} {unit}\n{:.1} min ago", decimals, p.y, -p.x))
            }
            HoverPosition::Elsewhere { .. } => None,
        })
        .show(ui, |plot| {
            plot.add(
                Span::new("Normal range", metric.lo..=metric.hi)
                    .axis(Axis::Y)
                    .fill(egui::Color32::from_white_alpha(8))
                    .border_width(0.0),
            );
            plot.line(Line::new(metric.label, PlotPoints::new(pts)).color(color).width(2.0));
        });
}

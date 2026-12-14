//! Equipment: the test-bench diagram, what needs attention, and the selected
//! machine's readings.

use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui};
use egui_plot::{Axis, HoverPosition, Line, Plot, PlotPoints, Span};

use crate::sim::{Machine, MachineState, Metric, Sim, Verdict, GRID_COLS, QUBITS};
use crate::theme::{self, bold, medium, secondary, Level, ACCENT, INK, LINE, SECONDARY, SURFACE};

pub struct State {
    pub bench: u8,
    pub selected: String,
    show_all: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { bench: 2, selected: "DR-02".into(), show_all: false }
    }
}

fn find<'a>(sim: &'a Sim, id: &str) -> Option<&'a Machine> {
    sim.machines.iter().find(|m| m.id == id)
}

fn get<'a>(m: Option<&'a Machine>, label: &str) -> Option<&'a Metric> {
    m.and_then(|m| m.metric(label))
}

fn state_word(s: MachineState) -> &'static str {
    match s {
        MachineState::Running => "OK",
        MachineState::Warning => "Out of range",
        MachineState::Fault => "Fault",
        MachineState::Maintenance => "Maintenance",
    }
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::title(ui, "Equipment");

    // ---- Test bench diagram.
    ui.horizontal(|ui| {
        for b in [1u8, 2] {
            let group = format!("Test bench {b}");
            let bad = sim
                .machines
                .iter()
                .filter(|m| m.group == group && matches!(m.state(), MachineState::Fault | MachineState::Warning))
                .count();
            let text = if bad == 0 { group.clone() } else { format!("{group} · {bad} need attention") };
            if ui.add(egui::Button::selectable(state.bench == b, RichText::new(text).family(medium()))).clicked() {
                state.bench = b;
            }
        }
    });
    ui.add_space(8.0);
    egui::Frame::new().fill(SURFACE).corner_radius(8).inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(id) = diagram(ui, sim, state) {
            state.selected = id;
        }
    });
    ui.add_space(28.0);

    // ---- Lists on the left, selected machine on the right.
    let gap = 32.0;
    let left = ((ui.available_width() - gap) * 0.42).floor();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(left, 0.0), Layout::top_down(Align::Min), |ui| lists(ui, sim, state));
        ui.add_space(gap);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
            if let Some(m) = find(sim, &state.selected) {
                detail(ui, m, sim.t);
            }
        });
    });
    ui.ctx().request_repaint();
}

fn machine_row(ui: &mut Ui, m: &Machine, selected: bool) -> bool {
    let st = m.state();
    let level = if st == MachineState::Running { Level::Good } else { st.level() };
    theme::row(ui, level, selected, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(m.name).family(medium()).size(19.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| theme::word(ui, level, state_word(st)));
        });
        let h = m.headline();
        let reading = if st == MachineState::Maintenance { "Planned maintenance".to_string() } else { format!("{} {}", h.label, h.fmt(h.value)) };
        ui.label(secondary(format!("{} · {reading}", m.id)));
    })
    .clicked()
}

fn lists(ui: &mut Ui, sim: &Sim, state: &mut State) {
    let attention: Vec<_> = sim.machines.iter().filter(|m| m.state() != MachineState::Running).collect();
    theme::section(ui, "Needs attention");
    if attention.is_empty() {
        ui.label(secondary("Nothing. All equipment is in range."));
    }
    for m in &attention {
        if machine_row(ui, m, m.id == state.selected) {
            state.selected = m.id.to_string();
        }
    }
    ui.add_space(12.0);
    let ok = sim.machines.len() - attention.len();
    ui.horizontal(|ui| {
        ui.label(secondary(format!("{ok} other machines in range.")));
        if ui.link(if state.show_all { "Hide" } else { "Show all" }).clicked() {
            state.show_all = !state.show_all;
        }
    });
    if state.show_all {
        ui.add_space(6.0);
        for m in sim.machines.iter().filter(|m| m.state() == MachineState::Running) {
            if machine_row(ui, m, m.id == state.selected) {
                state.selected = m.id.to_string();
            }
        }
    }
}

/// The selected machine: each reading as a big value with its last ten minutes.
pub fn detail(ui: &mut Ui, m: &Machine, now: f64) {
    ui.horizontal(|ui| {
        theme::section(ui, m.name);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let st = m.state();
            theme::word(ui, if st == MachineState::Running { Level::Good } else { st.level() }, state_word(st));
        });
    });
    ui.label(secondary(format!("{} · {} · {} {} today", m.id, m.area, m.output_today, m.output_label)));
    ui.add_space(12.0);
    for (i, x) in m.metrics.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(x.label).size(17.0).color(SECONDARY));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(secondary(format!("normal {} to {}", x.fmt(x.lo), x.fmt(x.hi))));
            });
        });
        let color = if x.level() == Level::Good { INK } else { x.level().color() };
        ui.label(RichText::new(x.fmt(x.value)).family(bold()).size(30.0).color(color));
        chart(ui, m.id, i, x, now);
        ui.add_space(12.0);
    }
}

fn chart(ui: &mut Ui, machine: &str, idx: usize, x: &Metric, now: f64) {
    let pts: Vec<[f64; 2]> = x.history.iter().map(|[t, v]| [(t - now) / 60.0, *v]).collect();
    let color = if x.level() == Level::Good { ACCENT } else { x.level().color() };
    let (unit, d) = (x.unit, x.decimals);
    Plot::new(format!("eq-{machine}-{idx}"))
        .height(110.0)
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .show_background(false)
        .include_y(x.lo)
        .include_y(x.hi)
        .x_axis_formatter(|m, _| format!("{:.0} min", m.value))
        .y_axis_formatter(move |m, _| format!("{:.*}", d, m.value))
        .label_formatter(move |h| match h {
            HoverPosition::NearDataPoint { position: p, .. } => Some(format!("{:.*} {unit}\n{:.1} min ago", d, p.y, -p.x)),
            HoverPosition::Elsewhere { .. } => None,
        })
        .show(ui, |plot| {
            plot.add(Span::new("Normal range", x.lo..=x.hi).axis(Axis::Y).fill(Color32::from_rgb(0xE9, 0xEC, 0xF0)).border_width(0.0));
            plot.line(Line::new(x.label, PlotPoints::new(pts)).color(color).width(2.0));
        });
}

// ---------------------------------------------------------------- diagram

const COPPER: Color32 = Color32::from_rgb(0xB0, 0x86, 0x4E);
const PIPE: Color32 = Color32::from_rgb(0x8C, 0x96, 0xA4);
const GAS: Color32 = Color32::from_rgb(0x3E, 0x7C, 0xC4);

fn tone(m: Option<&Machine>) -> Color32 {
    match m.map(Machine::state) {
        Some(MachineState::Warning) | Some(MachineState::Fault) => m.unwrap().state().level().color(),
        _ => PIPE,
    }
}

/// Name above, value below, value coloured only when out of range.
fn reading(p: &egui::Painter, pos: Pos2, align: Align2, name: &str, m: Option<&Metric>) {
    let r = p.text(pos, align, name, FontId::proportional(15.0), SECONDARY);
    if let Some(m) = m {
        let c = if m.level() == Level::Good { INK } else { m.level().color() };
        p.text(Pos2::new(pos.x, r.bottom() + 2.0), align, m.fmt(m.value), FontId::new(20.0, bold()), c);
    }
}

fn flow(p: &egui::Painter, path: &[Pos2], color: Color32, offset: f32) {
    p.add(Shape::line(path.to_vec(), Stroke::new(5.0, color.gamma_multiply(0.15))));
    p.extend(Shape::dashed_line_with_offset(path, Stroke::new(2.0, color), &[7.0], &[6.0], offset));
}

fn diagram(ui: &mut Ui, sim: &Sim, state: &State) -> Option<String> {
    let b = state.bench;
    let id = |p: &str| if p == "QPU-B" { format!("QPU-B{b}") } else { format!("{p}-0{b}") };
    let (dr, cmp, ctl, amp, qpu) = (find(sim, &id("DR")), find(sim, &id("CMP")), find(sim, &id("CTL")), find(sim, &id("AMP")), find(sim, &id("QPU-B")));

    let w = ui.available_width().min(1100.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 470.0), Sense::hover());
    let p = ui.painter_at(rect);
    let at = |fx: f32, y: f32| Pos2::new(rect.left() + fx * w, rect.top() + y);
    let t = ui.input(|i| i.time) as f32;
    let mut hits: Vec<(Rect, String)> = Vec::new();

    // Fridge: vacuum can with its plates.
    let can = Rect::from_min_max(at(0.33, 20.0), at(0.63, 440.0));
    p.rect_filled(can, 14, Color32::from_rgb(0xF0, 0xF2, 0xF5));
    p.rect_stroke(can, 14, Stroke::new(2.0, tone(dr)), egui::StrokeKind::Inside);
    hits.push((can, id("DR")));
    for (name, y, metric) in [
        ("Top plate", 50.0, None),
        ("4 K plate", 130.0, Some("4 K stage")),
        ("Still", 205.0, None),
        ("Mixing chamber", 290.0, Some("Mixing chamber")),
    ] {
        let m = metric.and_then(|l| get(dr, l));
        let bad = m.is_some_and(|m| m.level() != Level::Good);
        p.rect_filled(Rect::from_min_max(at(0.35, y - 4.0), at(0.61, y + 4.0)), 2, if bad { m.unwrap().level().color() } else { COPPER });
        if m.is_some() {
            reading(&p, at(0.31, y - 20.0), Align2::RIGHT_TOP, name, m);
        } else {
            p.text(at(0.31, y - 9.0), Align2::RIGHT_TOP, name, FontId::proportional(15.0), SECONDARY);
        }
    }

    // QPU chip under the mixing chamber.
    let chip = Rect::from_center_size(at(0.48, 360.0), egui::vec2(120.0, 76.0));
    p.rect_filled(chip, 6, SURFACE);
    p.rect_stroke(chip, 6, Stroke::new(2.0, if tone(qpu) == PIPE { INK } else { tone(qpu) }), egui::StrokeKind::Inside);
    hits.push((chip, id("QPU-B")));
    let in_test = sim.qpus.iter().find(|q| q.fridge == id("DR") && q.verdict == Verdict::Testing);
    let t1 = get(qpu, "Median T1");
    let rows = QUBITS / GRID_COLS;
    for i in 0..QUBITS {
        let (r, c) = (i / GRID_COLS, i % GRID_COLS);
        let centre = Pos2::new(
            chip.left() + 16.0 + c as f32 * ((chip.width() - 32.0) / (GRID_COLS - 1) as f32),
            chip.top() + 15.0 + r as f32 * ((chip.height() - 30.0) / (rows - 1) as f32),
        );
        let (dead, t1_us) = match in_test {
            Some(q) if q.done(3) => (!q.qubits[i].working, q.qubits[i].t1_us),
            _ => (false, t1.map(|m| m.value).unwrap_or(100.0)),
        };
        if dead {
            p.text(centre, Align2::CENTER_CENTER, "✕", FontId::proportional(12.0), theme::CRITICAL);
        } else {
            p.circle_filled(centre, 5.0, theme::ramp(((t1_us - 40.0) / 110.0) as f32));
        }
    }
    reading(&p, at(0.31, 340.0), Align2::RIGHT_TOP, "Qubit T1", t1);

    // Compressor feeding the pulse tube.
    let comp = Rect::from_min_max(at(0.02, 40.0), at(0.20, 150.0));
    p.rect_filled(comp, 10, SURFACE);
    p.rect_stroke(comp, 10, Stroke::new(2.0, tone(cmp)), egui::StrokeKind::Inside);
    hits.push((comp, id("CMP")));
    p.text(comp.left_top() + egui::vec2(14.0, 12.0), Align2::LEFT_TOP, "Compressor", FontId::new(18.0, medium()), INK);
    reading(&p, comp.left_top() + egui::vec2(14.0, 42.0), Align2::LEFT_TOP, "Cooling water", get(cmp, "Cooling water out"));
    let gas = if tone(cmp) == PIPE { GAS } else { tone(cmp) };
    flow(&p, &[at(0.20, 70.0), at(0.265, 70.0), at(0.265, 12.0), at(0.38, 12.0), at(0.38, 20.0)], gas, -t * 24.0);
    flow(&p, &[at(0.39, 20.0), at(0.39, 6.0), at(0.255, 6.0), at(0.255, 120.0), at(0.20, 120.0)], gas, -t * 24.0);
    p.line_segment([at(0.385, 20.0), at(0.385, 130.0)], Stroke::new(6.0, Color32::from_rgb(0xA9, 0xB1, 0xBC)));

    // Control electronics and the drive line down to the chip.
    let rack = Rect::from_min_max(at(0.79, 40.0), at(0.98, 150.0));
    p.rect_filled(rack, 10, SURFACE);
    p.rect_stroke(rack, 10, Stroke::new(2.0, tone(ctl)), egui::StrokeKind::Inside);
    hits.push((rack, id("CTL")));
    p.text(rack.left_top() + egui::vec2(14.0, 12.0), Align2::LEFT_TOP, "Control", FontId::new(18.0, medium()), INK);
    reading(&p, rack.left_top() + egui::vec2(14.0, 42.0), Align2::LEFT_TOP, "Decode latency", get(ctl, "QEC decode latency"));
    p.add(Shape::line(
        vec![at(0.79, 70.0), at(0.56, 70.0), at(0.56, chip.top() - 12.0), Pos2::new(chip.right() - 20.0, chip.top() - 12.0), Pos2::new(chip.right() - 20.0, chip.top())],
        Stroke::new(2.0, tone(ctl)),
    ));

    // Readout line back up through the amplifiers.
    let a_tone = tone(amp);
    p.add(Shape::line(vec![Pos2::new(chip.right(), chip.center().y), at(0.60, chip.center().y), at(0.60, 120.0), at(0.79, 120.0)], Stroke::new(2.0, a_tone)));
    for (y, label, metric) in [(250.0, "TWPA gain", "TWPA gain"), (150.0, "HEMT gain", "HEMT gain")] {
        let m = get(amp, metric);
        let fill = match m.map(Metric::level) {
            Some(Level::Good) | None => GAS,
            Some(l) => l.color(),
        };
        let tip = at(0.60, y);
        let tri = vec![tip, Pos2::new(tip.x + 12.0, tip.y + 22.0), Pos2::new(tip.x - 12.0, tip.y + 22.0)];
        p.add(Shape::convex_polygon(tri, fill, Stroke::NONE));
        hits.push((Rect::from_min_max(Pos2::new(tip.x - 16.0, tip.y - 4.0), Pos2::new(tip.x + 16.0, tip.y + 26.0)), id("AMP")));
        reading(&p, at(0.65, y - 4.0), Align2::LEFT_TOP, label, m);
    }

    // Hover and click.
    hits.sort_by(|a, b| a.0.area().total_cmp(&b.0.area()));
    for (r, hid) in hits.iter().filter(|(_, hid)| *hid == state.selected) {
        let _ = hid;
        p.rect_stroke(r.expand(4.0), 8, Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
    }
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let hovered = pointer.and_then(|pos| hits.iter().find(|(r, _)| r.contains(pos)));
    let mut clicked = None;
    if let Some((r, hid)) = hovered {
        p.rect_stroke(r.expand(4.0), 8, Stroke::new(1.0, LINE), egui::StrokeKind::Outside);
        let resp = ui.interact(*r, ui.scope_id().with(("part", hid)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            clicked = Some(hid.clone());
        }
    }
    clicked
}

//! Live diagram of a cryogenic test bench: the five hardware components and how
//! they connect, each coloured by its current state.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui};

use crate::pages::machines;
use crate::sim::{Machine, MachineState, Metric, Sim, Verdict, GRID_COLS, QUBITS};
use crate::theme::{self, Level, GOLD, MUTED, PANEL, TEXT};

pub struct State {
    pub bench: u8,
    /// Machine id of the selected component.
    pub selected: String,
}

impl Default for State {
    fn default() -> Self {
        Self { bench: 2, selected: "DR-02".into() }
    }
}

const COPPER: Color32 = Color32::from_rgb(0x8A, 0x6D, 0x3B);
const LINE_OK: Color32 = Color32::from_rgb(0x6E, 0x7C, 0x90);

fn find<'a>(sim: &'a Sim, id: &str) -> Option<&'a Machine> {
    sim.machines.iter().find(|m| m.id == id)
}

/// Colour for a component's lines and outlines: muted when fine, status colour when not.
fn tone(m: Option<&Machine>) -> Color32 {
    match m.map(Machine::state) {
        Some(MachineState::Running) | None => LINE_OK,
        Some(s) => s.level().color(),
    }
}

fn get<'a>(m: Option<&'a Machine>, label: &str) -> Option<&'a Metric> {
    m.and_then(|m| m.metric(label))
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::heading(
        ui,
        "Components",
        "Each cryogenic test bench as a live diagram. Hover a part for its readings, click it for charts.",
    );

    // Bench picker with the worst state of each bench.
    ui.horizontal(|ui| {
        for b in [1u8, 2] {
            let group = format!("Test bench {b}");
            let worst = sim
                .machines
                .iter()
                .filter(|m| m.group == group)
                .map(|m| m.state().level())
                .filter(|l| *l != Level::Neutral)
                .max()
                .unwrap_or(Level::Good);
            let text = RichText::new(format!("{}  {group}", worst.icon())).size(15.0);
            if ui.add(egui::Button::selectable(state.bench == b, text)).clicked() {
                state.bench = b;
                state.selected = format!("DR-0{b}");
            }
        }
    });
    ui.add_space(10.0);

    let mut clicked = None;
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        clicked = diagram(ui, sim, state);
        legend(ui);
    });
    if let Some(id) = clicked {
        state.selected = id;
    }
    ui.add_space(16.0);

    if let Some(m) = find(sim, &state.selected) {
        machines::detail(ui, m, sim.t);
    }
    // The flow lines are animated.
    ui.ctx().request_repaint();
}

fn legend(ui: &mut Ui) {
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        theme::status(ui, Level::Good, "In range");
        ui.add_space(6.0);
        theme::status(ui, Level::Warning, "Out of range");
        ui.add_space(6.0);
        theme::status(ui, Level::Critical, "Fault");
        ui.add_space(12.0);
        ui.label(RichText::new("Moving dashes: helium flow. Coloured lines and outlines: a part that needs attention.").small().color(MUTED));
    });
}

struct Hit {
    rect: Rect,
    id: String,
}

fn label_value(p: &egui::Painter, pos: Pos2, align: Align2, name: &str, metric: Option<&Metric>) -> Rect {
    let font = FontId::proportional(12.5);
    let name_rect = p.text(pos, align, name, font.clone(), MUTED);
    let Some(m) = metric else { return name_rect };
    let level = m.level();
    let below = Pos2::new(pos.x, name_rect.bottom() + 2.0);
    let value_rect = p.text(below, align, m.fmt(m.value), FontId::proportional(15.0), TEXT);
    // Status icon on the outer side of the value, never colour alone.
    let icon_pos = if align == Align2::RIGHT_TOP {
        Pos2::new(value_rect.left() - 6.0, value_rect.top())
    } else {
        Pos2::new(value_rect.right() + 6.0, value_rect.top())
    };
    let icon_align = if align == Align2::RIGHT_TOP { Align2::RIGHT_TOP } else { Align2::LEFT_TOP };
    p.text(icon_pos, icon_align, level.icon(), FontId::proportional(13.0), level.color());
    name_rect.union(value_rect)
}

fn flow(p: &egui::Painter, path: &[Pos2], color: Color32, offset: f32) {
    p.add(Shape::line(path.to_vec(), Stroke::new(5.0, color.gamma_multiply(0.18))));
    p.extend(Shape::dashed_line_with_offset(path, Stroke::new(2.0, color), &[7.0], &[6.0], offset));
}

fn amplifier(p: &egui::Painter, tip: Pos2, color: Color32) -> Rect {
    // Triangle pointing up: the signal travels up the readout line.
    let (w, h) = (22.0, 20.0);
    let pts = vec![tip, Pos2::new(tip.x + w / 2.0, tip.y + h), Pos2::new(tip.x - w / 2.0, tip.y + h)];
    p.add(Shape::convex_polygon(pts, color.gamma_multiply(0.85), Stroke::new(1.5, TEXT.gamma_multiply(0.6))));
    Rect::from_min_max(Pos2::new(tip.x - w / 2.0, tip.y), Pos2::new(tip.x + w / 2.0, tip.y + h))
}

fn diagram(ui: &mut Ui, sim: &Sim, state: &State) -> Option<String> {
    let b = state.bench;
    let id = |p: &str| if p == "QPU-B" { format!("QPU-B{b}") } else { format!("{p}-0{b}") };
    let dr = find(sim, &id("DR"));
    let cmp = find(sim, &id("CMP"));
    let ctl = find(sim, &id("CTL"));
    let amp = find(sim, &id("AMP"));
    let qpu = find(sim, &id("QPU-B"));

    let w = ui.available_width().min(1180.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 560.0), Sense::hover());
    let p = ui.painter_at(rect);
    let at = |fx: f32, y: f32| Pos2::new(rect.left() + fx * w, rect.top() + y);
    let t = ui.input(|i| i.time) as f32;
    let mut hits: Vec<Hit> = Vec::new();

    // ---- Dilution refrigerator: vacuum can and plates.
    let can = Rect::from_min_max(at(0.31, 56.0), at(0.65, 506.0));
    let dr_tone = tone(dr);
    p.rect_filled(can, 16, Color32::from_rgb(0x1D, 0x26, 0x35));
    p.rect_stroke(can, 16, Stroke::new(2.0, dr_tone), egui::StrokeKind::Inside);
    hits.push(Hit { rect: can, id: id("DR") });
    label_value(&p, at(0.48, 512.0), Align2::CENTER_TOP, "Vacuum jacket (OVC)", get(dr, "Vacuum jacket (OVC)"));

    let plates: [(&str, f32, Option<&str>, &str); 6] = [
        ("Top plate", 82.0, None, "300 K"),
        ("50 K plate", 142.0, None, "≈ 50 K"),
        ("4 K plate", 202.0, Some("4 K stage"), ""),
        ("Still", 262.0, Some("Still pressure"), ""),
        ("Cold plate", 322.0, None, "≈ 100 mK"),
        ("Mixing chamber", 382.0, Some("Mixing chamber"), ""),
    ];
    for (name, y, metric_label, nominal) in plates {
        let m = metric_label.and_then(|l| get(dr, l));
        let bad = m.is_some_and(|m| m.level() != Level::Good);
        let plate = Rect::from_min_max(at(0.33, y - 4.0), at(0.63, y + 4.0));
        p.rect_filled(plate, 2, if bad { m.unwrap().level().color() } else { COPPER });
        if m.is_some() {
            label_value(&p, at(0.295, y - 18.0), Align2::RIGHT_TOP, name, m);
        } else {
            let r = p.text(at(0.295, y - 9.0), Align2::RIGHT_TOP, name, FontId::proportional(12.5), MUTED);
            p.text(Pos2::new(r.left() - 8.0, r.top()), Align2::RIGHT_TOP, nominal, FontId::proportional(12.5), MUTED.gamma_multiply(0.7));
        }
    }

    // He-3 circulation loop inside the fridge.
    let circ = get(dr, "He-3 circulation");
    let down = [at(0.405, 60.0), at(0.405, 376.0)];
    let up = [at(0.425, 376.0), at(0.425, 258.0)];
    let circ_color = if circ.is_some_and(|m| m.level() != Level::Good) { circ.unwrap().level().color() } else { Color32::from_rgb(0x5C, 0x8F, 0xB8) };
    flow(&p, &down, circ_color, -t * 18.0);
    flow(&p, &up, circ_color, -t * 18.0);
    if let Some(m) = circ {
        p.text(at(0.432, 292.0), Align2::LEFT_TOP, format!("He-3 {}", m.fmt(m.value)), FontId::proportional(11.5), MUTED);
    }

    // ---- QPU chip at the bottom of the mixing chamber.
    let chip = Rect::from_center_size(at(0.48, 446.0), egui::vec2(110.0, 72.0));
    let q_tone = tone(qpu);
    p.rect_filled(chip, 6, PANEL);
    p.rect_stroke(chip, 6, Stroke::new(2.0, if q_tone == LINE_OK { GOLD } else { q_tone }), egui::StrokeKind::Inside);
    let in_test = sim
        .qpus
        .iter()
        .find(|q| q.fridge == id("DR") && q.verdict == Verdict::Testing);
    let t1 = get(qpu, "Median T1");
    let rows = QUBITS / GRID_COLS;
    for i in 0..QUBITS {
        let (r, c) = (i / GRID_COLS, i % GRID_COLS);
        let centre = Pos2::new(
            chip.left() + 14.0 + c as f32 * ((chip.width() - 28.0) / (GRID_COLS - 1) as f32),
            chip.top() + 14.0 + r as f32 * ((chip.height() - 28.0) / (rows - 1) as f32),
        );
        // Per-qubit T1 of the chip in test once measured; otherwise the bench's median.
        let (dead, t1_us) = match in_test {
            Some(q) if q.done(3) => (!q.qubits[i].working, q.qubits[i].t1_us),
            _ => (false, t1.map(|m| m.value).unwrap_or(100.0)),
        };
        if dead {
            p.text(centre, Align2::CENTER_CENTER, "✖", FontId::proportional(10.0), theme::CRITICAL);
        } else {
            p.circle_filled(centre, 4.5, theme::ramp(((t1_us - 40.0) / 110.0) as f32));
        }
    }
    hits.push(Hit { rect: chip, id: id("QPU-B") });
    let chip_label = match in_test {
        Some(q) => format!("QPU {} in test", q.serial),
        None => "QPU".into(),
    };
    p.text(Pos2::new(chip.center().x, chip.top() - 4.0), Align2::CENTER_BOTTOM, chip_label, FontId::proportional(11.5), MUTED);
    label_value(&p, at(0.66, 420.0), Align2::LEFT_TOP, "Median T1", t1);
    label_value(&p, at(0.66, 462.0), Align2::LEFT_TOP, "Two-qubit gate error", get(qpu, "Two-qubit gate error"));

    // ---- Compressor and pulse tube.
    let comp = Rect::from_min_max(at(0.03, 72.0), at(0.20, 196.0));
    let c_tone = tone(cmp);
    p.rect_filled(comp, 10, PANEL);
    p.rect_stroke(comp, 10, Stroke::new(2.0, c_tone), egui::StrokeKind::Inside);
    hits.push(Hit { rect: comp, id: id("CMP") });
    p.text(comp.left_top() + egui::vec2(12.0, 10.0), Align2::LEFT_TOP, "Compressor", FontId::proportional(14.0), TEXT);
    p.text(comp.left_top() + egui::vec2(12.0, 28.0), Align2::LEFT_TOP, id("CMP"), FontId::proportional(11.5), MUTED);
    label_value(&p, comp.left_top() + egui::vec2(12.0, 50.0), Align2::LEFT_TOP, "Cooling water out", get(cmp, "Cooling water out"));
    // Fan: spins while the compressor runs.
    let fan = comp.right_top() + egui::vec2(-26.0, 26.0);
    p.circle_stroke(fan, 13.0, Stroke::new(1.5, c_tone));
    for k in 0..3 {
        let a = t * 4.0 + k as f32 * std::f32::consts::TAU / 3.0;
        p.line_segment([fan, fan + egui::vec2(a.cos(), a.sin()) * 11.0], Stroke::new(2.0, c_tone));
    }
    let head = Rect::from_min_max(at(0.345, 28.0), at(0.375, 50.0));
    let supply = [at(0.20, 104.0), at(0.27, 104.0), at(0.27, 34.0), at(0.345, 34.0)];
    let ret = [at(0.345, 44.0), at(0.25, 44.0), at(0.25, 124.0), at(0.20, 124.0)];
    let gas = if c_tone == LINE_OK { Color32::from_rgb(0x5C, 0x8F, 0xB8) } else { c_tone };
    flow(&p, &supply, gas, -t * 24.0);
    flow(&p, &ret, gas, -t * 24.0);
    p.rect_filled(head, 3, Color32::from_rgb(0x3A, 0x47, 0x5A));
    p.line_segment([at(0.36, 50.0), at(0.36, 198.0)], Stroke::new(6.0, Color32::from_rgb(0x4A, 0x58, 0x6C)));
    p.text(at(0.27, 22.0), Align2::CENTER_BOTTOM, "Helium to pulse tube", FontId::proportional(11.0), MUTED);

    // ---- Control electronics rack and drive line.
    let rack = Rect::from_min_max(at(0.78, 60.0), at(0.97, 210.0));
    let k_tone = tone(ctl);
    p.rect_filled(rack, 8, PANEL);
    p.rect_stroke(rack, 8, Stroke::new(2.0, k_tone), egui::StrokeKind::Inside);
    hits.push(Hit { rect: rack, id: id("CTL") });
    p.text(rack.left_top() + egui::vec2(12.0, 10.0), Align2::LEFT_TOP, "Control electronics", FontId::proportional(14.0), TEXT);
    p.text(rack.left_top() + egui::vec2(12.0, 28.0), Align2::LEFT_TOP, id("CTL"), FontId::proportional(11.5), MUTED);
    label_value(&p, rack.left_top() + egui::vec2(12.0, 50.0), Align2::LEFT_TOP, "QEC decode latency", get(ctl, "QEC decode latency"));
    for (k, m) in ctl.map(|c| c.metrics.iter().collect::<Vec<_>>()).unwrap_or_default().into_iter().enumerate() {
        let led = rack.left_bottom() + egui::vec2(16.0 + k as f32 * 18.0, -18.0);
        let c = if m.level() == Level::Good { theme::GOOD } else { m.level().color() };
        p.circle_filled(led, 4.0, c);
    }
    let drive = [at(0.78, 96.0), at(0.555, 96.0), at(0.555, chip.top() - 10.0), Pos2::new(chip.right() - 18.0, chip.top() - 10.0), Pos2::new(chip.right() - 18.0, chip.top())];
    p.add(Shape::line(drive.to_vec(), Stroke::new(2.0, k_tone)));
    for y in [202.0, 322.0, 382.0] {
        let att = Rect::from_center_size(at(0.555, y), egui::vec2(10.0, 12.0));
        p.rect_filled(att, 2, Color32::from_rgb(0x3A, 0x47, 0x5A));
        p.rect_stroke(att, 2, Stroke::new(1.0, k_tone), egui::StrokeKind::Inside);
    }
    p.text(at(0.553, 228.0), Align2::RIGHT_TOP, "drive line, attenuated", FontId::proportional(11.0), MUTED);

    // ---- Readout line with the TWPA and HEMT amplifiers.
    let a_tone = tone(amp);
    let readout = [Pos2::new(chip.right(), chip.center().y), at(0.60, chip.center().y), at(0.60, 150.0), at(0.78, 150.0)];
    p.add(Shape::line(readout.to_vec(), Stroke::new(2.0, a_tone)));
    let twpa_m = get(amp, "TWPA gain");
    let hemt_m = get(amp, "HEMT gain");
    let fill = |m: Option<&Metric>| match m.map(Metric::level) {
        Some(Level::Good) | None => Color32::from_rgb(0x5C, 0x8F, 0xB8),
        Some(l) => l.color(),
    };
    let twpa = amplifier(&p, at(0.60, 346.0), fill(twpa_m));
    let hemt = amplifier(&p, at(0.60, 212.0), fill(hemt_m));
    hits.push(Hit { rect: twpa.expand(6.0), id: id("AMP") });
    hits.push(Hit { rect: hemt.expand(6.0), id: id("AMP") });
    label_value(&p, at(0.66, 336.0), Align2::LEFT_TOP, "TWPA amplifier gain", twpa_m);
    label_value(&p, at(0.66, 204.0), Align2::LEFT_TOP, "HEMT amplifier gain", hemt_m);
    label_value(&p, at(0.66, 262.0), Align2::LEFT_TOP, "Readout SNR", get(amp, "Readout SNR"));
    p.text(at(0.785, 154.0), Align2::LEFT_TOP, "readout in", FontId::proportional(11.0), MUTED);

    // ---- Interaction: hover for readings, click to select; selection outlined in gold.
    // Smaller parts sit on top of the fridge, so test them first.
    hits.sort_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let hovered = pointer.and_then(|pos| hits.iter().find(|h| h.rect.contains(pos)));
    let mut clicked = None;
    for h in hits.iter().filter(|h| h.id == state.selected) {
        p.rect_stroke(h.rect.expand(3.0), 8, Stroke::new(2.0, GOLD), egui::StrokeKind::Outside);
    }
    if let Some(h) = hovered {
        p.rect_stroke(h.rect.expand(3.0), 8, Stroke::new(1.0, TEXT), egui::StrokeKind::Outside);
        let resp = ui.interact(h.rect, ui.scope_id().with(("part", &h.id)), Sense::click());
        if resp.clicked() {
            clicked = Some(h.id.clone());
        }
        if let Some(m) = find(sim, &h.id) {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_ui(|ui| {
                ui.label(RichText::new(format!("{} · {}", m.id, m.name)).strong());
                ui.label(RichText::new(m.component.name()).small().color(MUTED));
                theme::status(ui, m.state().level(), m.state().label());
                egui::Grid::new(("tip", m.id)).num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    for x in &m.metrics {
                        ui.label(RichText::new(x.label).color(MUTED));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(x.level().icon()).color(x.level().color()));
                            ui.label(x.fmt(x.value));
                        });
                        ui.end_row();
                    }
                });
                ui.label(RichText::new("Click for charts").small().color(MUTED));
            });
        }
    }
    clicked
}

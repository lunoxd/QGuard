use eframe::egui::{self, Color32, RichText, Sense, Stroke, Ui};

use crate::sim::{GRID_COLS, QUBITS, Qpu, Qubit, Sim, TEST_STAGES, Verdict};
use crate::theme::{self, ACCENT, INK, Level, bold, medium, secondary};

pub struct State {
    pub selected: String,
    /// Which measurement colours the qubit map.
    pub measure: Measure,
}

impl Default for State {
    fn default() -> Self {
        Self { selected: "QPU24-0416".into(), measure: Measure::T1 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Measure {
    Frequency,
    T1,
    T2,
    Gate,
    Readout,
}

impl Measure {
    const ALL: [Measure; 5] = [Measure::Frequency, Measure::T1, Measure::T2, Measure::Gate, Measure::Readout];

    fn name(self) -> &'static str {
        match self {
            Measure::Frequency => "Frequency",
            Measure::T1 => "T1",
            Measure::T2 => "T2",
            Measure::Gate => "Gate fidelity",
            Measure::Readout => "Readout",
        }
    }

    /// The test stage that measures it.
    fn stage(self) -> usize {
        match self {
            Measure::Frequency => 2,
            Measure::T1 | Measure::T2 => 3,
            Measure::Gate => 4,
            Measure::Readout => 5,
        }
    }

    fn value(self, q: &Qubit) -> f64 {
        match self {
            Measure::Frequency => q.freq_ghz,
            Measure::T1 => q.t1_us,
            Measure::T2 => q.t2_us,
            Measure::Gate => q.f1q,
            Measure::Readout => q.readout,
        }
    }

    fn fmt(self, v: f64) -> String {
        match self {
            Measure::Frequency => format!("{v:.3} GHz"),
            Measure::T1 | Measure::T2 => format!("{v:.0} µs"),
            Measure::Gate => format!("{v:.2} %"),
            Measure::Readout => format!("{v:.1} %"),
        }
    }

    /// Shading scale (light to dark). For all but frequency, darker is better.
    fn scale(self) -> (f64, f64) {
        match self {
            Measure::Frequency => (4.55, 5.0),
            Measure::T1 => (40.0, 150.0),
            Measure::T2 => (30.0, 130.0),
            Measure::Gate => (99.7, 100.0),
            Measure::Readout => (95.0, 99.6),
        }
    }
}

/// Map background and tile colours, a dark slate with a gold scale.
const MAP_BG: Color32 = Color32::from_rgb(0x20, 0x2A, 0x3C);
const GOLD_LIGHT: [u8; 3] = [0xDC, 0xCA, 0x8E];
const GOLD_DARK: [u8; 3] = [0x74, 0x68, 0x45];
const DEAD: Color32 = Color32::from_rgb(0x3A, 0x44, 0x56);

fn gold(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgb(mix(GOLD_LIGHT[0], GOLD_DARK[0]), mix(GOLD_LIGHT[1], GOLD_DARK[1]), mix(GOLD_LIGHT[2], GOLD_DARK[2]))
}

fn verdict(q: &Qpu) -> (Level, String) {
    match q.verdict {
        Verdict::Pass => (Level::Good, "Passed".into()),
        Verdict::Fail => (Level::Critical, "Failed".into()),
        Verdict::Testing => (Level::Neutral, format!("Testing · {:.0} %", q.progress() * 100.0)),
    }
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::title(ui, "QPU tests");

    let done: Vec<_> = sim.qpus.iter().filter(|q| q.verdict != Verdict::Testing).collect();
    let passed = done.iter().filter(|q| q.verdict == Verdict::Pass).count();
    let failed = done.len() - passed;
    let y = if done.is_empty() { "–".into() } else { format!("{:.0}%", 100.0 * passed as f64 / done.len() as f64) };
    theme::figures(
        ui,
        &[
            (passed.to_string(), "passed", INK),
            (failed.to_string(), "failed", if failed > 0 { theme::CRITICAL } else { INK }),
            (y, "pass rate", INK),
            ((sim.qpus.len() - done.len()).to_string(), "in test", INK),
        ],
    );
    ui.add_space(22.0);

    if ui.available_width() < 860. {
        egui::ComboBox::from_id_salt("unit").width(ui.available_width()).selected_text(&state.selected).show_ui(ui, |ui| {
            for q in sim.qpus.iter().rev() {
                ui.selectable_value(&mut state.selected, q.serial.clone(), format!("{} · {} · {}", q.serial, q.fridge, verdict(q).1));
            }
        });
        if let Some(q) = sim.qpus.iter().find(|q| q.serial == state.selected) {
            ui.label(secondary(format!("{} · batch {}", q.fridge, q.batch)));
            unit(ui, q, &mut state.measure);
        }
        return;
    }
    // The detail column reads a copy; a new selection shows on the next frame.
    let shown = state.selected.clone();
    let measure = &mut state.measure;
    theme::split(
        ui,
        0.4,
        |ui| {
            theme::section(ui, "Choose a QPU");
            for q in sim.qpus.iter().rev() {
                let (level, text) = verdict(q);
                let clicked = theme::row(ui, level, q.serial == state.selected, |ui| {
                    theme::row_head(ui, &q.serial, 17.0, level, &text);
                    ui.label(secondary(format!("{} · batch {}", q.fridge, q.batch)));
                })
                .clicked();
                if clicked {
                    state.selected = q.serial.clone();
                }
            }
        },
        |ui| {
            if let Some(q) = sim.qpus.iter().find(|q| q.serial == shown) {
                unit(ui, q, measure);
            }
        },
    );
}

fn unit(ui: &mut Ui, q: &Qpu, measure: &mut Measure) {
    let (level, text) = verdict(q);
    theme::section(ui, &q.serial);
    let color = if q.verdict == Verdict::Testing { INK } else { level.color() };
    ui.label(RichText::new(text).family(bold()).size(26.0).color(color));
    ui.add_space(6.0);

    if q.verdict == Verdict::Testing {
        let (name, secs) = TEST_STAGES[q.stage];
        ui.label(format!("Stage {} of {}: {name}", q.stage + 1, TEST_STAGES.len()));
        ui.add(egui::ProgressBar::new(q.stage_elapsed as f32 / secs as f32).desired_height(8.0).fill(ACCENT));
    } else if let Some(t) = &q.finished_at {
        ui.label(secondary(format!("Finished {t} in {}", q.fridge)));
    }
    ui.add_space(16.0);

    // Measured checks only, failures first.
    let checks = q.checks();
    let mut measured: Vec<_> = checks.iter().filter(|c| q.done(c.stage)).collect();
    if !measured.is_empty() {
        measured.sort_by_key(|c| c.pass);
        theme::section(ui, "Results");
        for c in measured {
            ui.horizontal_wrapped(|ui| {
                ui.label(c.label);
                ui.label(RichText::new(&c.value).family(medium()));
                if c.pass {
                    theme::word(ui, Level::Good, "Pass");
                } else {
                    theme::word(ui, Level::Critical, &format!("Fail · needs {}", c.limit));
                }
            });
        }
        ui.add_space(16.0);
    }

    theme::section(ui, "Qubit test map");
    qubit_map(ui, q, measure);
}

fn qubit_map(ui: &mut Ui, q: &Qpu, measure: &mut Measure) {
    ui.horizontal_wrapped(|ui| {
        for m in Measure::ALL {
            let ready = q.done(m.stage());
            let pick = ui.add_enabled(ready, egui::Button::selectable(*measure == m, m.name()));
            if pick.clicked() {
                *measure = m;
            }
            if !ready {
                pick.on_disabled_hover_text(format!("Measured in stage {}: {}", m.stage() + 1, TEST_STAGES[m.stage()].0));
            }
        }
    });
    ui.add_space(6.0);
    let m = *measure;
    let measured = q.done(m.stage());
    // Working is known after spectroscopy.
    let probed = q.done(2);
    let (lo, hi) = m.scale();

    egui::Frame::new().fill(MAP_BG).corner_radius(10).inner_margin(12).show(ui, |ui| {
        let gap = 12.0;
        let cell = ((ui.available_width() - gap * (GRID_COLS - 1) as f32) / GRID_COLS as f32).clamp(40.0, 92.0);
        let rows = QUBITS / GRID_COLS;
        let size = egui::vec2(GRID_COLS as f32 * (cell + gap) - gap, rows as f32 * (cell + gap) - gap);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect.expand(3.0));
        for (i, qb) in q.qubits.iter().enumerate() {
            let (r, c) = (i / GRID_COLS, i % GRID_COLS);
            let cr = egui::Rect::from_min_size(
                rect.min + egui::vec2(c as f32 * (cell + gap), r as f32 * (cell + gap)),
                egui::vec2(cell, cell),
            );
            let resp = ui.interact(cr, ui.scope_id().with(("qb", &q.serial, i)), Sense::hover());
            let dead = probed && !qb.working;
            let t = ((m.value(qb) - lo) / (hi - lo)) as f32;
            let fill = if dead {
                DEAD
            } else if measured {
                gold(t)
            } else {
                gold(0.45).gamma_multiply(0.35)
            };
            let ink = if dead || !measured || t > 0.45 { Color32::from_rgb(0xF4, 0xEF, 0xE0) } else { INK };
            p.rect_filled(cr, 8, fill);
            if resp.hovered() {
                p.rect_stroke(cr, 8, Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Outside);
            }
            let big = egui::FontId::new((cell * 0.24).clamp(12.0, 21.0), egui::FontFamily::Proportional);
            let small = egui::FontId::new((cell * 0.14).clamp(9.0, 12.0), medium());
            let name = format!("Q{i}");
            if dead {
                p.text(cr.center(), egui::Align2::CENTER_CENTER, format!("{name} ✕"), big, theme::CRITICAL.gamma_multiply(1.4));
            } else if measured && cell >= 64.0 {
                p.text(cr.center() - egui::vec2(0.0, cell * 0.1), egui::Align2::CENTER_CENTER, name, big, ink);
                p.text(cr.center() + egui::vec2(0.0, cell * 0.2), egui::Align2::CENTER_CENTER, m.fmt(m.value(qb)), small, ink);
            } else {
                p.text(cr.center(), egui::Align2::CENTER_CENTER, name, big, ink);
            }
            resp.on_hover_ui(|ui| {
                ui.label(RichText::new(format!("Qubit Q{i}")).family(medium()));
                if !probed {
                    ui.label("Not measured yet");
                    return;
                }
                if !qb.working {
                    ui.label("Not working");
                    return;
                }
                ui.label(format!("{:.3} GHz", qb.freq_ghz));
                if q.done(3) {
                    ui.label(format!("T1 {:.0} µs, T2 {:.0} µs", qb.t1_us, qb.t2_us));
                }
                if q.done(4) {
                    ui.label(format!("Gate fidelity {:.2} %", qb.f1q));
                }
                if q.done(5) {
                    ui.label(format!("Readout {:.1} %", qb.readout));
                }
            });
        }
    });
    ui.add_space(6.0);
    let note = if !measured {
        format!("{} shows after stage {}: {}.", m.name(), m.stage() + 1, TEST_STAGES[m.stage()].0)
    } else if m == Measure::Frequency {
        format!("Shade is frequency, {} (light) to {} (dark). ✕ means not working.", m.fmt(lo), m.fmt(hi))
    } else {
        format!("Shade is {}, {} (light) to {} (dark). Darker is better. ✕ means not working.", m.name(), m.fmt(lo), m.fmt(hi))
    };
    ui.label(secondary(note));
}

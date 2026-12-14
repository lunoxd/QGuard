use eframe::egui::{self, RichText, Sense, Stroke, Ui};

use crate::sim::{GRID_COLS, QUBITS, Qpu, Sim, TEST_STAGES, Verdict};
use crate::theme::{self, ACCENT, INK, Level, bold, medium, secondary};

pub struct State {
    pub selected: String,
}

impl Default for State {
    fn default() -> Self {
        Self { selected: "QPU24-0416".into() }
    }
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
            unit(ui, q);
        }
        return;
    }
    // The detail column reads a copy; a new selection shows on the next frame.
    let shown = state.selected.clone();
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
                unit(ui, q);
            }
        },
    );
}

fn unit(ui: &mut Ui, q: &Qpu) {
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

    if q.done(2) {
        ui.collapsing("Qubit map", |ui| qubit_map(ui, q));
    }
}

fn qubit_map(ui: &mut Ui, q: &Qpu) {
    let measured = q.done(3);
    // Cells shrink with the space available.
    let gap = 5.0;
    let cell = ((ui.available_width() - gap * (GRID_COLS - 1) as f32) / GRID_COLS as f32).clamp(34.0, 54.0);
    let rows = QUBITS / GRID_COLS;
    let size = egui::vec2(GRID_COLS as f32 * (cell + gap) - gap, rows as f32 * (cell + gap) - gap);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect.expand(3.0));
    for (i, qb) in q.qubits.iter().enumerate() {
        let (r, c) = (i / GRID_COLS, i % GRID_COLS);
        let cr =
            egui::Rect::from_min_size(rect.min + egui::vec2(c as f32 * (cell + gap), r as f32 * (cell + gap)), egui::vec2(cell, cell));
        let resp = ui.interact(cr, ui.scope_id().with(("qb", &q.serial, i)), Sense::hover());
        let (fill, ink, label) = if !qb.working {
            (egui::Color32::from_rgb(0xF8, 0xE1, 0xE1), theme::CRITICAL, "✕".to_string())
        } else if measured {
            let t = ((qb.t1_us - 40.0) / 110.0) as f32;
            (theme::ramp(t), if t > 0.5 { egui::Color32::WHITE } else { INK }, format!("{:.0}", qb.t1_us))
        } else {
            (theme::HOVER, INK, format!("Q{i}"))
        };
        p.rect_filled(cr, 6, fill);
        if resp.hovered() {
            p.rect_stroke(cr, 6, Stroke::new(2.0, INK), egui::StrokeKind::Outside);
        }
        p.text(cr.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::new((cell * 0.3).clamp(11.0, 16.0), medium()), ink);
        resp.on_hover_ui(|ui| {
            ui.label(RichText::new(format!("Qubit Q{i}")).family(medium()));
            if !qb.working {
                ui.label("Not working");
                return;
            }
            ui.label(format!("{:.3} GHz", qb.freq_ghz));
            if measured {
                ui.label(format!("T1 {:.0} µs, T2 {:.0} µs", qb.t1_us, qb.t2_us));
            }
        });
    }
    ui.add_space(6.0);
    let note = if measured {
        "Numbers are T1 in µs. Darker is longer, which is better. ✕ means not working."
    } else {
        "T1 shows after the coherence stage."
    };
    ui.label(secondary(note));
}

use eframe::egui::{self, Align, Layout, RichText, Sense, Stroke, Ui};

use crate::sim::{GRID_COLS, Qpu, QUBITS, Sim, TEST_STAGES, Verdict};
use crate::theme::{self, Level, GOLD, MUTED, TEXT};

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
        Verdict::Testing => (Level::Neutral, format!("Testing {:.0} %", q.progress() * 100.0)),
    }
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::heading(
        ui,
        "QPU testing",
        "24-qubit superconducting QPUs, characterised in the dilution refrigerators",
    );

    let done: Vec<_> = sim.qpus.iter().filter(|q| q.verdict != Verdict::Testing).collect();
    let passed = done.iter().filter(|q| q.verdict == Verdict::Pass).count();
    let testing = sim.qpus.len() - done.len();
    ui.horizontal_wrapped(|ui| {
        theme::status(ui, Level::Good, &format!("{passed} passed"));
        ui.add_space(8.0);
        theme::status(ui, Level::Critical, &format!("{} failed", done.len() - passed));
        ui.add_space(8.0);
        theme::status(ui, Level::Neutral, &format!("{testing} in test"));
        ui.add_space(8.0);
        if !done.is_empty() {
            ui.label(
                RichText::new(format!("Yield {:.0} %", 100.0 * passed as f64 / done.len() as f64))
                    .color(MUTED),
            );
        }
    });
    ui.add_space(12.0);

    let gap = 20.0;
    let left_w = ((ui.available_width() - gap) * 0.48).floor();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            unit_list(ui, sim, state);
        });
        ui.add_space(gap);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                if let Some(q) = sim.qpus.iter().find(|q| q.serial == state.selected) {
                    unit_detail(ui, q);
                }
            },
        );
    });
}

fn unit_list(ui: &mut Ui, sim: &Sim, state: &mut State) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section(ui, "Units");
        egui::Grid::new("qpus")
            .striped(true)
            .num_columns(5)
            .spacing([14.0, 9.0])
            .show(ui, |ui| {
                for h in ["Serial", "Fridge", "Qubits", "Median T1", "Result"] {
                    ui.label(RichText::new(h).small().color(MUTED));
                }
                ui.end_row();
                // Newest first.
                for q in sim.qpus.iter().rev() {
                    let selected = q.serial == state.selected;
                    if ui.selectable_label(selected, &q.serial).clicked() {
                        state.selected = q.serial.clone();
                    }
                    ui.label(q.fridge);
                    if q.done(2) {
                        ui.label(format!("{} / {QUBITS}", q.working_count()));
                    } else {
                        ui.label(RichText::new("—").color(MUTED));
                    }
                    if q.done(3) {
                        ui.label(format!("{:.0} µs", q.median_t1()));
                    } else {
                        ui.label(RichText::new("—").color(MUTED));
                    }
                    let (level, text) = verdict(q);
                    theme::status(ui, level, &text);
                    ui.end_row();
                }
            });
    });
}

fn unit_detail(ui: &mut Ui, q: &Qpu) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section(ui, &q.serial);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (level, text) = verdict(q);
                theme::status(ui, level, &text);
            });
        });
        let when = match &q.finished_at {
            Some(t) => format!("finished {t}"),
            None => "test running".into(),
        };
        ui.label(
            RichText::new(format!("Batch {} · {} · {when}", q.batch, q.fridge)).color(MUTED),
        );
        ui.add_space(12.0);

        sequence(ui, q);
        ui.add_space(14.0);
        qubit_map(ui, q);
        ui.add_space(14.0);
        checks(ui, q);
    });
}

/// The test sequence, with the running stage's progress.
fn sequence(ui: &mut Ui, q: &Qpu) {
    ui.label(RichText::new("Test sequence").strong());
    ui.add_space(4.0);
    let failed = q.verdict == Verdict::Fail;
    egui::Grid::new(("seq", &q.serial)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        for (i, (name, secs)) in TEST_STAGES.iter().enumerate() {
            if q.done(i) {
                let stage_failed = q.checks().iter().any(|c| c.stage == i && !c.pass);
                if stage_failed {
                    theme::status(ui, Level::Critical, name);
                    ui.label(RichText::new("Failed").color(MUTED));
                } else {
                    theme::status(ui, Level::Good, name);
                    ui.label(RichText::new("Done").color(MUTED));
                }
            } else if i == q.stage && !failed && q.verdict == Verdict::Testing {
                theme::status(ui, Level::Warning, name);
                ui.add(
                    egui::ProgressBar::new(q.stage_elapsed as f32 / *secs as f32)
                        .desired_width(120.0)
                        .desired_height(6.0)
                        .fill(GOLD),
                );
            } else {
                ui.label(RichText::new(format!("○  {name}")).color(MUTED));
                ui.label(RichText::new(if failed { "Skipped" } else { "Waiting" }).color(MUTED));
            }
            ui.end_row();
        }
    });
}

/// 4 × 6 chip layout, each qubit shaded by T1 once coherence is measured.
fn qubit_map(ui: &mut Ui, q: &Qpu) {
    ui.label(RichText::new("Qubit map").strong());
    let measured = q.done(3);
    let found = q.done(2);
    ui.label(
        RichText::new(if measured {
            "Shade shows T1. Hover a qubit for its measurements."
        } else if found {
            "Spectroscopy done. T1 shows after the coherence stage."
        } else {
            "Qubits are mapped after spectroscopy."
        })
        .small()
        .color(MUTED),
    );
    ui.add_space(6.0);

    let (t_lo, t_hi) = (40.0, 150.0);
    let cell = 46.0;
    let gap = 6.0;
    let rows = QUBITS / GRID_COLS;
    let size = egui::vec2(
        GRID_COLS as f32 * cell + (GRID_COLS - 1) as f32 * gap,
        rows as f32 * cell + (rows - 1) as f32 * gap,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect.expand(2.0));

    for (i, qb) in q.qubits.iter().enumerate() {
        let (r, c) = (i / GRID_COLS, i % GRID_COLS);
        let min = rect.min + egui::vec2(c as f32 * (cell + gap), r as f32 * (cell + gap));
        let cr = egui::Rect::from_min_size(min, egui::vec2(cell, cell));
        let resp = ui.interact(cr, ui.scope_id().with(("qb", &q.serial, i)), Sense::hover());

        let (fill, text_color) = if !found {
            (theme::RAISED, MUTED)
        } else if !qb.working {
            (egui::Color32::from_rgb(0x2A, 0x1E, 0x22), theme::CRITICAL)
        } else if measured {
            let t = ((qb.t1_us - t_lo) / (t_hi - t_lo)) as f32;
            (theme::ramp(t), if t > 0.55 { egui::Color32::from_rgb(0x1A, 0x16, 0x0E) } else { TEXT })
        } else {
            (theme::RAISED, TEXT)
        };
        p.rect_filled(cr, 4, fill);
        if resp.hovered() {
            p.rect_stroke(cr, 4, Stroke::new(2.0, TEXT), egui::StrokeKind::Outside);
        }
        let label = if found && !qb.working { "✖".to_string() } else { format!("Q{i}") };
        p.text(cr.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), text_color);

        if found {
            resp.on_hover_ui(|ui| {
                ui.label(RichText::new(format!("Qubit Q{i}")).strong());
                if !qb.working {
                    ui.label("Not working: no response in spectroscopy");
                    return;
                }
                ui.label(format!("Frequency {:.3} GHz", qb.freq_ghz));
                if measured {
                    ui.label(format!("T1 {:.0} µs · T2 {:.0} µs", qb.t1_us, qb.t2_us));
                }
                if q.done(4) {
                    ui.label(format!("1Q gate fidelity {:.3} %", qb.f1q));
                }
                if q.done(5) {
                    ui.label(format!("Readout fidelity {:.1} %", qb.readout));
                }
            });
        }
    }

    if measured {
        ui.add_space(6.0);
        ramp_legend(ui, t_lo, t_hi);
    }
}

fn ramp_legend(ui: &mut Ui, lo: f64, hi: f64) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("T1 {lo:.0} µs")).small().color(MUTED));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(140.0, 8.0), Sense::hover());
        let steps = 28;
        let w = rect.width() / steps as f32;
        for s in 0..steps {
            let r = egui::Rect::from_min_size(
                rect.min + egui::vec2(s as f32 * w, 0.0),
                egui::vec2(w + 0.5, rect.height()),
            );
            ui.painter().rect_filled(r, 0, theme::ramp(s as f32 / (steps - 1) as f32));
        }
        ui.label(RichText::new(format!("{hi:.0} µs or more")).small().color(MUTED));
        ui.add_space(10.0);
        ui.label(RichText::new("✖").small().color(theme::CRITICAL));
        ui.label(RichText::new("not working").small().color(MUTED));
    });
}

fn checks(ui: &mut Ui, q: &Qpu) {
    ui.label(RichText::new("Pass criteria").strong());
    ui.add_space(4.0);
    egui::Grid::new(("checks", &q.serial))
        .striped(true)
        .num_columns(4)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            for h in ["Check", "Measured", "Limit", "Result"] {
                ui.label(RichText::new(h).small().color(MUTED));
            }
            ui.end_row();
            for c in q.checks() {
                ui.label(c.label);
                if q.done(c.stage) {
                    ui.label(c.value);
                    ui.label(RichText::new(c.limit).color(MUTED));
                    if c.pass {
                        theme::status(ui, Level::Good, "Pass");
                    } else {
                        theme::status(ui, Level::Critical, "Fail");
                    }
                } else {
                    ui.label(RichText::new("—").color(MUTED));
                    ui.label(RichText::new(c.limit).color(MUTED));
                    ui.label(RichText::new("Not measured").color(MUTED));
                }
                ui.end_row();
            }
        });
}

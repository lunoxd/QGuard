use eframe::egui::{self, Align, Layout, RichText, Ui};
use egui_plot::{Axis, Line, MarkerShape, Plot, PlotPoints, Points, Span, VLine};

use crate::replay::{self, AiState, Loading, Op, Replay, Setup, Source, WatchSpec, AUTO_AI_ALERTS};
use crate::theme::{self, Level, GOLD, MUTED, TEXT};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CustomKind {
    HuggingFace,
    File,
}

pub struct Custom {
    kind: CustomKind,
    dataset: String,
    config: String,
    split: String,
    filter: String,
    location: String,
    zip_member: String,
    max_rows: usize,
    failure_column: String,
    failure_op: Op,
    failure_value: f64,
}

impl Default for Custom {
    fn default() -> Self {
        Self {
            kind: CustomKind::File,
            dataset: String::new(),
            config: "default".into(),
            split: "train".into(),
            filter: String::new(),
            location: "https://archive.ics.uci.edu/ml/machine-learning-databases/00601/ai4i2020.csv".into(),
            zip_member: String::new(),
            max_rows: 2000,
            failure_column: String::new(),
            failure_op: Op::Equals,
            failure_value: 1.0,
        }
    }
}

pub struct State {
    presets: Vec<Setup>,
    /// Index into presets; presets.len() means "your own data".
    choice: usize,
    custom: Custom,
    pub loading: Option<Loading>,
    error: Option<String>,
    pub replay: Option<Replay>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            presets: replay::presets(),
            choice: 1,
            custom: Custom::default(),
            loading: None,
            error: None,
            replay: None,
        }
    }
}

impl State {
    /// Called every frame, whichever page is showing, so playback keeps going.
    pub fn update(&mut self, dt: f32, ctx: &egui::Context) {
        if let Some(l) = &self.loading {
            match l.poll() {
                Ok(Some(mut r)) => {
                    // Aim for about a minute of playback.
                    r.speed = SPEEDS.iter().copied().find(|s| *s >= r.data.rows as f32 / 60.0).unwrap_or(2000.0);
                    r.playing = true;
                    self.replay = Some(r);
                    self.loading = None;
                }
                Err(e) => {
                    self.error = Some(e);
                    self.loading = None;
                }
                Ok(None) => {}
            }
        }
        if let Some(r) = &mut self.replay {
            r.update(dt, ctx);
            if r.playing {
                ctx.request_repaint();
            }
        }
    }

    /// One line for the sidebar.
    pub fn summary(&self) -> (Level, String) {
        if self.loading.is_some() {
            return (Level::Neutral, "Loading data…".into());
        }
        match &self.replay {
            None => (Level::Neutral, "Replay real data".into()),
            Some(r) => {
                let n = r.alerts.len();
                let state = if r.playing { "playing" } else if r.finished() { "finished" } else { "paused" };
                let level = r.alerts.iter().map(|a| a.level).max().unwrap_or(Level::Good);
                (level, format!("{n} alert{} · {state}", if n == 1 { "" } else { "s" }))
            }
        }
    }

    fn custom_setup(&self) -> Result<Setup, String> {
        let c = &self.custom;
        let source = match c.kind {
            CustomKind::HuggingFace => {
                if c.dataset.trim().is_empty() {
                    return Err("Enter a Hugging Face dataset id, like owner/name.".into());
                }
                Source::HuggingFace {
                    dataset: c.dataset.trim().into(),
                    config: c.config.trim().into(),
                    split: c.split.trim().into(),
                    filter: Some(c.filter.trim().to_string()).filter(|f| !f.is_empty()),
                }
            }
            CustomKind::File => {
                if c.location.trim().is_empty() {
                    return Err("Enter a link or a file path.".into());
                }
                Source::File {
                    location: c.location.trim().into(),
                    zip_member: Some(c.zip_member.trim().to_string()).filter(|m| !m.is_empty()),
                }
            }
        };
        Ok(Setup {
            title: match &source {
                Source::HuggingFace { dataset, .. } => dataset.clone(),
                Source::File { location, .. } => location.rsplit('/').next().unwrap_or(location).to_string(),
            },
            component: "Unknown".into(),
            expect: "Your data".into(),
            about: "A dataset loaded by the user. Column meanings are not documented beyond their names.".into(),
            source,
            max_rows: c.max_rows,
            skip_rows: 0,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: replay::XAxis { column: None, label: "row".into(), scale: 1.0 },
            watch: vec![],
            failure: Some(c.failure_column.trim().to_string()).filter(|s| !s.is_empty()).map(|column| replay::FailureRule {
                column,
                op: c.failure_op,
                value: c.failure_value,
                label: "Row labelled as a failure".into(),
                detail_columns: vec![],
            }),
            baseline_rows: (c.max_rows / 5).max(20),
        })
    }
}

const SPEEDS: [f32; 7] = [1.0, 5.0, 20.0, 100.0, 250.0, 500.0, 2000.0];

pub fn show(ui: &mut Ui, state: &mut State) {
    theme::heading(
        ui,
        "Simulation",
        "Replay real-world data from Hugging Face or any link, and see what QGuard and the AI raise",
    );

    data_card(ui, state);
    ui.add_space(18.0);

    if let Some(r) = &mut state.replay {
        controls(ui, r);
        ui.add_space(14.0);
        let gap = 20.0;
        let left = ((ui.available_width() - gap) * 0.6).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left, 0.0), Layout::top_down(Align::Min), |ui| charts(ui, r));
            ui.add_space(gap);
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                alerts(ui, r)
            });
        });
    }
}

fn data_card(ui: &mut Ui, state: &mut State) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section(ui, "Data");
        let n = state.presets.len();
        egui::Grid::new("presets").num_columns(3).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
            for h in ["Dataset", "Part of the stack", "What to expect"] {
                ui.label(RichText::new(h).small().color(MUTED));
            }
            ui.end_row();
            for (i, p) in state.presets.iter().enumerate() {
                if ui.selectable_label(state.choice == i, &p.title).clicked() {
                    state.choice = i;
                }
                ui.label(RichText::new(&p.component).color(MUTED));
                ui.label(RichText::new(&p.expect).color(MUTED));
                ui.end_row();
            }
            if ui.selectable_label(state.choice == n, "Your own data: Hugging Face, a link or a file").clicked() {
                state.choice = n;
            }
            ui.label(RichText::new("Any").color(MUTED));
            ui.label(RichText::new("You decide").color(MUTED));
            ui.end_row();
        });
        ui.add_space(10.0);

        if state.choice < n {
            let p = &state.presets[state.choice];
            ui.label(&p.about);
            ui.label(RichText::new(format!("Source: {}", p.source.describe())).small().color(MUTED));
        } else {
            custom_form(ui, &mut state.custom);
        }
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            let busy = state.loading.is_some();
            if ui.add_enabled(!busy, egui::Button::new("Load and play")).clicked() {
                let setup = if state.choice < n { Ok(state.presets[state.choice].clone()) } else { state.custom_setup() };
                match setup {
                    Ok(s) => {
                        state.error = None;
                        state.replay = None;
                        state.loading = Some(Loading::start(s, ui.ctx()));
                    }
                    Err(e) => state.error = Some(e),
                }
            }
            if let Some(l) = &state.loading {
                ui.spinner();
                ui.label(RichText::new(l.progress.lock().unwrap().clone()).color(MUTED));
            }
        });
        if let Some(e) = &state.error {
            theme::status(ui, Level::Critical, &format!("Could not load the data: {e}"));
        }
        ui.label(
            RichText::new(
                "The cryogenic amplifier dataset you found (Zenodo 13268665) is one 4.2 GB archive, too big to stream. \
                 Download it, then load one of its CSV files here as your own data.",
            )
            .small()
            .color(MUTED),
        );
    });
}

fn custom_form(ui: &mut Ui, c: &mut Custom) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut c.kind, CustomKind::File, "Link or file (CSV, or a zip with a CSV)");
        ui.radio_value(&mut c.kind, CustomKind::HuggingFace, "Hugging Face dataset");
    });
    egui::Grid::new("custom").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        match c.kind {
            CustomKind::File => {
                ui.label("Link or path");
                ui.add(egui::TextEdit::singleline(&mut c.location).desired_width(560.0));
                ui.end_row();
                ui.label("File inside zip");
                ui.add(egui::TextEdit::singleline(&mut c.zip_member).hint_text("optional; first .csv if empty").desired_width(560.0));
                ui.end_row();
            }
            CustomKind::HuggingFace => {
                ui.label("Dataset");
                ui.add(egui::TextEdit::singleline(&mut c.dataset).hint_text("owner/name").desired_width(560.0));
                ui.end_row();
                ui.label("Config and split");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut c.config).desired_width(160.0));
                    ui.add(egui::TextEdit::singleline(&mut c.split).desired_width(160.0));
                });
                ui.end_row();
                ui.label("Only rows where");
                ui.add(
                    egui::TextEdit::singleline(&mut c.filter)
                        .hint_text("optional SQL condition, e.g. \"engine\"=1")
                        .desired_width(560.0),
                );
                ui.end_row();
            }
        }
        ui.label("Rows to load");
        ui.add(egui::DragValue::new(&mut c.max_rows).range(50..=50_000).speed(50));
        ui.end_row();
        ui.label("Failure label");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut c.failure_column).hint_text("column, optional").desired_width(200.0));
            egui::ComboBox::from_id_salt("op").selected_text(c.failure_op.symbol()).width(50.0).show_ui(ui, |ui| {
                for op in Op::ALL {
                    ui.selectable_value(&mut c.failure_op, op, op.symbol());
                }
            });
            ui.add(egui::DragValue::new(&mut c.failure_value).speed(0.1));
        });
        ui.end_row();
    });
    ui.label(
        RichText::new("After loading, choose which columns to watch. The first fifth of the rows teach QGuard what normal looks like.")
            .small()
            .color(MUTED),
    );
}

fn controls(ui: &mut Ui, r: &mut Replay) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section(ui, &r.setup.title);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&r.setup.component).color(MUTED));
            });
        });
        ui.horizontal(|ui| {
            let label = if r.playing { "Pause" } else if r.finished() { "Play again" } else { "Play" };
            if ui.button(label).clicked() {
                if r.finished() {
                    r.reset();
                }
                r.playing = !r.playing;
            }
            if ui.button("Restart").clicked() {
                r.reset();
                r.playing = true;
            }
            if ui.add_enabled(!r.finished(), egui::Button::new("Skip to end")).clicked() {
                r.run_to_end();
            }
            ui.add_space(12.0);
            ui.label(RichText::new("Speed").color(MUTED));
            egui::ComboBox::from_id_salt("speed")
                .selected_text(format!("{} rows/s", r.speed))
                .show_ui(ui, |ui| {
                    for s in SPEEDS {
                        ui.selectable_value(&mut r.speed, s, format!("{s} rows/s"));
                    }
                });
        });
        let frac = r.cursor as f32 / r.data.rows.max(1) as f32;
        let at = r.cursor.min(r.data.rows.saturating_sub(1));
        ui.add(
            egui::ProgressBar::new(frac)
                .desired_height(6.0)
                .fill(GOLD)
                .desired_width(ui.available_width()),
        );
        let learning = r.cursor < r.baseline_rows();
        ui.label(
            RichText::new(format!(
                "Row {} of {} · {:.2} {}{}",
                r.cursor,
                r.data.rows,
                r.x.get(at).copied().unwrap_or(0.0),
                r.setup.x.label,
                if learning {
                    format!(" · learning normal ranges from the first {} rows, no alerts yet", r.baseline_rows())
                } else {
                    String::new()
                }
            ))
            .color(MUTED),
        );
        if let Some(f) = &r.setup.failure {
            let found = if r.failure_col.is_some() { "" } else { " (column not found in this data)" };
            ui.label(
                RichText::new(format!("Also alerts when {} {} {}: {}{found}", f.column, f.op.symbol(), f.value, f.label))
                    .color(MUTED),
            );
        }
    });
}

fn charts(ui: &mut Ui, r: &mut Replay) {
    theme::section(ui, "Readings");
    let end = r.cursor.min(r.data.rows);
    let (x0, x1) = (r.x.first().copied().unwrap_or(0.0), r.x.last().copied().unwrap_or(1.0));
    let base_x = r.x.get(r.baseline_rows().min(r.data.rows.saturating_sub(1))).copied();
    let mut remove = None;

    for wi in 0..r.watches.len() {
        let (alert_rows, current) = {
            let w = &r.watches[wi];
            let rows: Vec<usize> = r
                .alerts
                .iter()
                .filter(|a| a.watch == Some(wi) || a.also.iter().any(|t| t.starts_with(&w.spec.label)))
                .map(|a| a.row)
                .collect();
            let cur = if end > 0 { w.value(&r.data, end - 1) } else { f64::NAN };
            (rows, cur)
        };
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let w = &mut r.watches[wi];
            ui.horizontal(|ui| {
                ui.label(RichText::new(&w.spec.label).strong());
                if w.spec.label != w.spec.column {
                    ui.label(RichText::new(format!("column {}", w.spec.column)).small().color(MUTED));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Stop watching").clicked() {
                        remove = Some(w.col);
                    }
                    if current.is_finite() {
                        let level = if current < w.lo || current > w.hi { Level::Warning } else { Level::Good };
                        theme::status(ui, level, &w.fmt(current));
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Normal range").small().color(MUTED));
                let speed = ((w.hi - w.lo).abs() / 200.0).max(1e-6);
                ui.add(egui::DragValue::new(&mut w.lo).speed(speed).max_decimals(4));
                ui.label(RichText::new("to").small().color(MUTED));
                ui.add(egui::DragValue::new(&mut w.hi).speed(speed).max_decimals(4));
                ui.label(RichText::new(&w.spec.unit).small().color(MUTED));
            });

            let col = w.col;
            let transform = w.spec.transform;
            let pts: Vec<[f64; 2]> = (0..end)
                .filter_map(|i| {
                    let v = r.data.columns[col].values[i];
                    let v = match transform {
                        replay::Transform::Scale(k) => v * k,
                        replay::Transform::AutoMicros => if v.abs() < 0.01 { v * 1e6 } else { v },
                    };
                    v.is_finite().then(|| [r.x[i], v])
                })
                .collect();
            let marks: Vec<[f64; 2]> = alert_rows
                .iter()
                .filter_map(|&i| pts.iter().find(|p| p[0] == r.x[i]).copied())
                .collect();
            let (lo, hi) = (w.lo, w.hi);
            Plot::new(("sim", wi, col))
                .height(140.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .allow_boxed_zoom(false)
                .show_background(false)
                .include_x(x0)
                .include_x(x1)
                .x_axis_label(r.setup.x.label.clone())
                .show(ui, |plot| {
                    if lo.is_finite() && hi.is_finite() {
                        plot.add(
                            Span::new("Normal range", lo..=hi)
                                .axis(Axis::Y)
                                .fill(egui::Color32::from_white_alpha(8))
                                .border_width(0.0),
                        );
                    }
                    if let Some(bx) = base_x {
                        plot.add(VLine::new("End of learning", bx).color(MUTED).width(1.0));
                    }
                    plot.line(Line::new(w.spec.label.clone(), PlotPoints::new(pts)).color(GOLD).width(1.5));
                    if !marks.is_empty() {
                        plot.points(
                            Points::new("Alert", PlotPoints::new(marks))
                                .shape(MarkerShape::Circle)
                                .radius(5.0)
                                .color(theme::CRITICAL),
                        );
                    }
                });
        });
        ui.add_space(10.0);
    }
    if let Some(c) = remove {
        r.remove_watch(c);
    }

    // Add another column to watch.
    let watched: Vec<usize> = r.watches.iter().map(|w| w.col).collect();
    let options: Vec<usize> = r.data.numeric_columns().into_iter().filter(|c| !watched.contains(c)).collect();
    if !options.is_empty() {
        let mut pick = None;
        egui::ComboBox::from_id_salt("add_watch")
            .selected_text("Watch another column…")
            .width(260.0)
            .show_ui(ui, |ui| {
                for c in options {
                    if ui.selectable_label(false, &r.data.columns[c].name).clicked() {
                        pick = Some(c);
                    }
                }
            });
        if let Some(c) = pick {
            let name = r.data.columns[c].name.clone();
            r.add_watch(WatchSpec::plain(&name));
        }
    }
}

fn alerts(ui: &mut Ui, r: &mut Replay) {
    ui.horizontal(|ui| {
        theme::section(ui, "Alerts");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("AI writes the first {AUTO_AI_ALERTS} per run"))
                    .small()
                    .color(MUTED),
            );
        });
    });
    if r.alerts.is_empty() {
        let text = if r.cursor < r.baseline_rows() {
            "Learning what normal looks like. Alerts start after that."
        } else {
            "No alerts. Every watched reading is in its normal range."
        };
        ui.label(RichText::new(text).color(MUTED));
        return;
    }
    let mut ask = None;
    for (id, a) in r.alerts.iter().enumerate().rev() {
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = match &a.ai {
                AiState::Done { title, .. } => title.clone(),
                _ => a.trigger.split(',').next().unwrap_or(&a.trigger).to_string(),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(a.level.icon()).color(a.level.color()));
                ui.label(RichText::new(title).strong().color(TEXT));
            });
            ui.label(
                RichText::new(format!("Row {} · {:.2} {}", a.row + 1, a.x, r.setup.x.label))
                    .small()
                    .color(MUTED),
            );
            match &a.ai {
                AiState::Waiting => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Waiting for the AI…").color(MUTED));
                    });
                }
                AiState::Writing => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("The AI is writing this alert…").color(MUTED));
                    });
                }
                AiState::Done { summary, explanation, failure_mode, actions, .. } => {
                    if !summary.is_empty() {
                        ui.label(summary);
                    }
                    if !explanation.is_empty() {
                        ui.label(RichText::new(explanation).color(MUTED));
                    }
                    if !failure_mode.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Likely failure mode").small().color(MUTED));
                            ui.label(RichText::new(failure_mode).small().color(GOLD));
                        });
                    }
                    for (n, act) in actions.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{}.", n + 1)).color(MUTED));
                            ui.label(act);
                        });
                    }
                }
                AiState::Failed(e) => {
                    theme::status(ui, Level::Warning, &format!("The AI could not write this alert: {e}"));
                    if ui.small_button("Try again").clicked() {
                        ask = Some(id);
                    }
                }
                AiState::NotSent => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Not sent to the AI.").color(MUTED));
                        if ui.small_button("Ask the AI").clicked() {
                            ask = Some(id);
                        }
                    });
                }
            }
            egui::CollapsingHeader::new(RichText::new("What tripped").small().color(MUTED))
                .id_salt(("tripped", id))
                .show(ui, |ui| {
                    ui.label(RichText::new(&a.trigger).small());
                    for t in &a.also {
                        ui.label(RichText::new(t).small());
                    }
                });
            if a.notified {
                ui.label(RichText::new("Sent as a Mac notification").small().color(MUTED));
            }
        });
        ui.add_space(8.0);
    }
    if let Some(id) = ask {
        r.ask_ai(id);
    }
}

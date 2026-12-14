use eframe::egui::{self, Align, Layout, RichText, Ui};
use egui_plot::{Axis, HLine, Line, LineStyle, MarkerShape, Plot, PlotPoints, Points, Span, VLine};

use crate::forecast::Risk;

use crate::replay::{self, AiState, Loading, Op, Replay, Setup, Source, WatchSpec};
use crate::theme::{self, ACCENT, INK, Level, SECONDARY, bold, medium, secondary};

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
            presets: crate::scenarios::ALL.into_iter().map(|s| s.setup()).chain(replay::presets()).collect(),
            choice: 0,
            custom: Custom::default(),
            loading: None,
            error: None,
            replay: None,
        }
    }
}

impl State {
    pub fn start_heat_example(&mut self, ctx: &egui::Context, recorded: bool) {
        self.choice = if recorded {
            self.presets.iter().position(|s| matches!(s.source, Source::LeedsExcerpt)).expect("Leeds scenario")
        } else {
            0
        };
        self.loading = Some(Loading::start(self.presets[self.choice].clone(), ctx));
    }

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
                Source::Demo(_) | Source::LeedsExcerpt => unreachable!(),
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

pub fn show(ui: &mut Ui, state: &mut State) -> bool {
    let mut explain = false;
    theme::title(ui, "Scenarios");
    data_picker(ui, state);
    ui.add_space(24.0);

    if state.replay.is_none() && state.loading.is_none() && state.error.is_none() {
        theme::word(ui, Level::Good, "Ready · No scenario running");
    }
    let mut clear = false;
    if let Some(r) = &mut state.replay {
        let demo = matches!(r.setup.source, Source::Demo(_));
        if demo {
            theme::section(ui, &format!("Simulation · {}", r.setup.title));
            if r.finished() {
                let pass = crate::scenarios::passed(r);
                theme::word(
                    ui,
                    if pass { Level::Good } else { Level::Warning },
                    if pass { "Test passed · Expected behavior observed" } else { "Check result · Unexpected behavior" },
                );
            }
        } else if matches!(r.setup.source, Source::LeedsExcerpt) {
            theme::section(ui, "Recorded experiment · Leeds cryostat");
            if let Some(w) = r.watches.iter().find(|w| w.spec.column == "MC RuO2 T(K)") {
                if r.cursor > 0 {
                    let peak = (0..r.cursor).map(|i| w.value(&r.data, i)).fold(f64::NEG_INFINITY, f64::max);
                    let now = w.value(&r.data, r.cursor - 1);
                    let status = if r.cursor < r.baseline_rows() {
                        "Learning baseline"
                    } else if now > w.hi {
                        "Above baseline"
                    } else if now < w.lo {
                        "Below baseline"
                    } else {
                        "Within baseline"
                    };
                    ui.label(
                        RichText::new(format!("{status} · Now {} · Peak {}", w.fmt(now), w.fmt(peak)))
                            .family(medium())
                            .color(ACCENT),
                    );
                }
            }
        } else {
            theme::section(ui, &r.setup.title);
        }
        controls(ui, r);
        ui.horizontal_wrapped(|ui| {
            ui.label(secondary("AI model"));
            crate::pages::model_picker(ui, "scenario", 190.);
            if r.cursor > 0 && ui.button("Ask AI about this run").clicked() {
                explain = true;
            }
            clear = ui.button("End scenario").clicked();
        });
        ui.add_space(20.0);
        // Charts need the replay mutably and alerts too, so draw them one after another
        // in two columns when there is room.
        if ui.available_width() < 860.0 {
            forecast_card(ui, r);
            ui.add_space(12.0);
            alerts(ui, r);
            ui.collapsing("Sensor charts", |ui| charts(ui, r));
        } else {
            let gap = 28.0;
            let left = ((ui.available_width() - gap) * 0.6).floor();
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(left, 0.0), Layout::top_down(Align::Min), |ui| charts(ui, r));
                ui.add_space(gap);
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                    forecast_card(ui, r);
                    ui.add_space(12.0);
                    alerts(ui, r)
                });
            });
        }
    }
    if clear {
        state.replay = None;
    }
    explain
}

fn data_picker(ui: &mut Ui, state: &mut State) {
    let n = state.presets.len();
    let demos = crate::scenarios::ALL.len();
    ui.horizontal_wrapped(|ui| {
        for (i, name) in [(0, "Heat rise"), (1, "Saw overheating"), (demos, "Recorded heat rise")] {
            if ui.selectable_label(state.choice == i, name).clicked() {
                state.choice = i;
            }
        }
    });
    let recorded = state.presets.get(state.choice).is_some_and(|s| matches!(s.source, Source::LeedsExcerpt));
    let demo = state.choice < demos;
    let current = if state.choice < n { state.presets[state.choice].title.clone() } else { "Your own data".to_string() };
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("dataset")
            .selected_text(RichText::new(current).family(medium()))
            .width((ui.available_width() - 164.0).clamp(140.0, 480.0))
            .truncate()
            .show_ui(ui, |ui| {
                for (i, p) in state.presets.iter().enumerate() {
                    if i == 0 {
                        ui.label(secondary("Built-in simulations"));
                    }
                    if i == demos {
                        ui.separator();
                        ui.label(secondary("Recorded datasets"));
                    }
                    ui.selectable_value(&mut state.choice, i, &p.title);
                }
                ui.selectable_value(&mut state.choice, n, "Your own data");
            });
        let busy = state.loading.is_some();
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(RichText::new(if demo || recorded { "Run scenario" } else { "Load data" }).family(medium())),
            )
            .clicked()
        {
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
            ui.label(secondary(l.progress.lock().unwrap().clone()));
        }
    });
    ui.add_space(6.0);
    if state.choice < n {
        let p = &state.presets[state.choice];
        if recorded {
            ui.label(secondary("Recorded heat rise · 1,200 samples · 60 s at default speed"));
            ui.collapsing("About this experiment", |ui| {
                ui.label(&p.about);
                ui.label(secondary(p.source.describe()));
            });
        } else if demo {
            let rows = crate::scenarios::ROWS;
            ui.label(secondary(format!("{} · {rows} s of readings · about 50 s at default speed", p.component)));
            ui.label(&p.about);
            ui.collapsing("Test case", |ui| {
                ui.label(format!("Expected result · {}", p.expect));
                ui.label(format!("{} baseline samples · {} samples in total", p.baseline_rows, crate::scenarios::ROWS));
                if let Some(f) = &p.failure {
                    ui.label(format!("Process limit · {} {} {}", f.column, f.op.symbol(), f.value));
                }
                for w in &p.watch {
                    ui.label(format!("{} ({})", w.label, w.unit));
                }
                ui.label(secondary("Source · src/scenarios.rs"));
            });
        } else {
            ui.collapsing("Dataset details", |ui| {
                ui.label(secondary(format!("{} · {}", p.component, p.expect)));
                ui.add(egui::Label::new(&p.about).wrap());
            });
        }
    } else {
        custom_form(ui, &mut state.custom);
    }
    if let Some(e) = &state.error {
        theme::word(ui, Level::Critical, &format!("Could not load: {e}"));
    }
}

fn custom_form(ui: &mut Ui, c: &mut Custom) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut c.kind, CustomKind::File, "Link or file");
        ui.radio_value(&mut c.kind, CustomKind::HuggingFace, "Hugging Face");
    });
    ui.vertical(|ui| {
        match c.kind {
            CustomKind::File => {
                ui.label("Link or path");
                ui.add(egui::TextEdit::singleline(&mut c.location).desired_width(ui.available_width().min(600.0)));
                ui.add_space(4.0);
                ui.label("File in zip");
                ui.add(
                    egui::TextEdit::singleline(&mut c.zip_member)
                        .hint_text("optional")
                        .desired_width(ui.available_width().min(600.0)),
                );
                ui.add_space(4.0);
            }
            CustomKind::HuggingFace => {
                ui.label("Dataset");
                ui.add(
                    egui::TextEdit::singleline(&mut c.dataset)
                        .hint_text("owner/name")
                        .desired_width(ui.available_width().min(600.0)),
                );
                ui.add_space(4.0);
                ui.label("Config, split");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut c.config).desired_width((ui.available_width() / 2.0 - 12.0).min(180.0)),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut c.split).desired_width((ui.available_width() / 2.0 - 12.0).min(180.0)),
                    );
                });
                ui.add_space(4.0);
                ui.label("Only rows where");
                ui.add(
                    egui::TextEdit::singleline(&mut c.filter)
                        .hint_text("optional, e.g. \"engine\"=1")
                        .desired_width(ui.available_width().min(600.0)),
                );
                ui.add_space(4.0);
            }
        }
        ui.label("Rows");
        ui.add(egui::DragValue::new(&mut c.max_rows).range(50..=50_000).speed(50));
        ui.add_space(4.0);
        ui.label("Failure column");
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut c.failure_column).hint_text("optional").desired_width(220.0));
            egui::ComboBox::from_id_salt("op").selected_text(c.failure_op.symbol()).width(60.0).show_ui(ui, |ui| {
                for op in Op::ALL {
                    ui.selectable_value(&mut c.failure_op, op, op.symbol());
                }
            });
            ui.add(egui::DragValue::new(&mut c.failure_value).speed(0.1));
        });
        ui.add_space(4.0);
    });
}

fn controls(ui: &mut Ui, r: &mut Replay) {
    ui.horizontal_wrapped(|ui| {
        let label = if r.playing {
            "Pause"
        } else if r.finished() {
            "Play again"
        } else {
            "Play"
        };
        if ui.add(egui::Button::new(RichText::new(label).family(medium())).min_size(egui::vec2(110.0, 38.0))).clicked() {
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
        egui::ComboBox::from_id_salt("speed").selected_text(format!("{} rows/s", r.speed)).show_ui(ui, |ui| {
            for s in SPEEDS {
                ui.selectable_value(&mut r.speed, s, format!("{s} rows/s"));
            }
        });
    });
    ui.add_space(8.0);
    ui.add(egui::ProgressBar::new(r.cursor as f32 / r.data.rows.max(1) as f32).desired_height(8.0).fill(ACCENT));
    let at = r.cursor.saturating_sub(1).min(r.data.rows.saturating_sub(1));
    let mut line =
        format!("Row {} of {} · {:.1} {}", r.cursor, r.data.rows, r.x.get(at).copied().unwrap_or(0.0), r.setup.x.label);
    if r.cursor < r.baseline_rows() {
        line.push_str(" · learning what normal looks like");
    } else if r.forecast_holding() {
        line.push_str(" · paused while the AI reads the trend");
    }
    ui.label(secondary(line));
}

fn charts(ui: &mut Ui, r: &mut Replay) {
    theme::section(ui, "Readings");
    let end = r.cursor.min(r.data.rows);
    let (x0, x1) = (r.x.first().copied().unwrap_or(0.0), r.x.last().copied().unwrap_or(1.0));
    let base_x = r.x.get(r.baseline_rows().min(r.data.rows.saturating_sub(1))).copied();
    let warned_x = r.alerts.iter().find(|a| a.watch.is_some()).map(|a| a.x);
    let flagged_x = r.forecast.first_flag().map(|f| f.x);
    // Where the newest worried forecast expects the limit (or range exit).
    let expected_x = r.forecast.latest().and_then(|f| f.done().filter(|p| p.risk > Risk::Normal)?.eta.map(|e| f.x + e));
    let limit = r.setup.failure.as_ref().filter(|_| matches!(r.setup.source, Source::Demo(_))).map(|f| (f.column.clone(), f.value));
    let mut remove = None;

    for wi in 0..r.watches.len() {
        let alert_rows: Vec<usize> = {
            let w = &r.watches[wi];
            r.alerts
                .iter()
                .filter(|a| a.watch == Some(wi) || a.also.iter().any(|t| t.starts_with(&w.spec.label)))
                .map(|a| a.row)
                .collect()
        };
        let current = if end > 0 { r.watches[wi].value(&r.data, end - 1) } else { f64::NAN };
        let w = &mut r.watches[wi];
        let out = current.is_finite() && (current < w.lo || current > w.hi);
        ui.label(RichText::new(&w.spec.label).size(15.0).color(SECONDARY));
        if current.is_finite() {
            let color = if out { theme::WARNING } else { INK };
            ui.label(RichText::new(w.fmt(current)).family(bold()).size(24.0).color(color));
        }
        ui.label(secondary(format!("Baseline {} to {}", w.fmt(w.lo), w.fmt(w.hi))));
        if !matches!(r.setup.source, Source::Demo(_)) {
            ui.push_id(w.col, |ui| {
                ui.collapsing("Adjust limits", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let speed = ((w.hi - w.lo).abs() / 200.).max(1e-6);
                        ui.add(egui::DragValue::new(&mut w.lo).speed(speed).max_decimals(4));
                        ui.label("to");
                        ui.add(egui::DragValue::new(&mut w.hi).speed(speed).max_decimals(4));
                        if ui.small_button("Remove").clicked() {
                            remove = Some(w.col);
                        }
                    });
                })
            });
        }
        let col = w.col;
        let transform = w.spec.transform;
        let pts: Vec<[f64; 2]> = (0..end)
            .filter_map(|i| {
                let v = r.data.columns[col].values[i];
                let v = match transform {
                    replay::Transform::Scale(k) => v * k,
                    replay::Transform::AutoMicros => {
                        if v.abs() < 0.01 {
                            v * 1e6
                        } else {
                            v
                        }
                    }
                };
                v.is_finite().then(|| [r.x[i], v])
            })
            .collect();
        let marks: Vec<[f64; 2]> = alert_rows.iter().filter_map(|&i| pts.iter().find(|p| p[0] == r.x[i]).copied()).collect();
        let (lo, hi) = (w.lo, w.hi);
        let limit_y = limit.as_ref().filter(|(c, _)| *c == w.spec.column).map(|(_, v)| *v);
        if let Some(y) = limit_y {
            ui.label(RichText::new(format!("Process limit {}", w.fmt(y))).size(13.).color(theme::CRITICAL));
        }
        let mut plot = Plot::new(("replay", wi, col));
        if let Some(y) = limit_y {
            plot = plot.include_y(y);
        }
        plot
            .height(110.0)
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
                        Span::new("Normal", lo..=hi)
                            .axis(Axis::Y)
                            .fill(egui::Color32::from_rgb(0xE9, 0xEC, 0xF0))
                            .border_width(0.0),
                    );
                }
                if let Some(bx) = base_x {
                    plot.add(VLine::new("Learning ends", bx).color(SECONDARY).width(1.0));
                }
                if let Some(fx) = flagged_x {
                    plot.add(VLine::new("AI flagged", fx).color(theme::AI).width(2.0));
                }
                if let Some(ex) = expected_x.filter(|e| *e <= x1 * 1.05) {
                    plot.add(VLine::new("AI expects it here", ex).color(theme::AI).width(1.2).style(LineStyle::dashed_loose()));
                }
                if let Some(wx) = warned_x {
                    plot.add(VLine::new("Rule alert", wx).color(theme::WARNING).width(1.5));
                }
                if let Some(y) = limit_y {
                    plot.add(HLine::new("Process limit", y).color(theme::CRITICAL).width(1.2));
                }
                plot.line(Line::new(w.spec.label.clone(), PlotPoints::new(pts)).color(ACCENT).width(1.8));
                if !marks.is_empty() {
                    plot.points(
                        Points::new("Alert", PlotPoints::new(marks))
                            .shape(MarkerShape::Circle)
                            .radius(6.0)
                            .color(theme::CRITICAL),
                    );
                }
            });
        ui.add_space(18.0);
    }
    if let Some(c) = remove {
        r.remove_watch(c);
    }

    let watched: Vec<usize> = r.watches.iter().map(|w| w.col).collect();
    let options: Vec<usize> = r.data.numeric_columns().into_iter().filter(|c| !watched.contains(c)).collect();
    if !options.is_empty() {
        let mut pick = None;
        egui::ComboBox::from_id_salt("add_watch").selected_text("Add a reading").width(280.0).show_ui(ui, |ui| {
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

/// One quiet, non-modal popup per run. The scenario continues in the background.
pub fn notice(ctx: &egui::Context, state: &mut State) -> bool {
    let Some(run) = state.replay.as_mut() else { return false };
    if !run.notice_visible(ctx.input(|i| i.time)) {
        return false;
    }
    let mut open = false;
    let mut dismiss = false;
    let flag = run.forecast.first_flag().filter(|_| run.alerts.is_empty()).and_then(|f| f.done()).cloned();
    egui::Window::new(if flag.is_some() { "AI prediction" } else { "Scenario alert" })
        .anchor(egui::Align2::RIGHT_TOP, [-18., 18.])
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .movable(false)
        .default_width(334.)
        .show(ctx, |ui| {
            ui.set_width(334.);
            theme::word(ui, Level::Warning, &run.setup.component);
            ui.label(RichText::new(&run.setup.title).family(medium()));
            match &flag {
                Some(p) => {
                    ui.label(RichText::new(&p.prediction).color(theme::AI));
                }
                None => {
                    ui.label(run.alerts[0].trigger.split(',').next().unwrap_or_default());
                }
            }
            ui.horizontal(|ui| {
                open = ui.button(if flag.is_some() { "View prediction" } else { "View analysis" }).clicked();
                dismiss = ui.button("Dismiss").clicked();
            });
        });
    if open || dismiss {
        run.dismiss_notice();
    }
    open
}

pub fn incident_panel(ui: &mut Ui, state: &mut State) {
    theme::title(ui, "Alerts");
    ui.label(secondary(format!("AI model · {}", crate::llm::model_name(&crate::llm::model()))));
    if let Some(r) = state.replay.as_mut() {
        if !r.forecast.items.is_empty() {
            forecast_card(ui, r);
            ui.add_space(12.);
        }
        if !r.alerts.is_empty() {
            alerts(ui, r);
            ui.add_space(8.);
            ui.separator();
        } else {
            theme::word(ui, Level::Good, "Scenario · No alerts");
        }
    }
}

/// A position on the run's x axis, with sensible decimals for seconds or hours.
fn at(r: &Replay, x: f64) -> String {
    let span = r.x.last().copied().unwrap_or(1.).abs();
    let d = if span >= 100. { 0 } else if span >= 10. { 1 } else { 2 };
    format!("{x:.d$} {}", r.setup.x.label)
}

/// The AI's live forecast: made before any rule alert, from the readings seen so far.
fn forecast_card(ui: &mut Ui, r: &mut Replay) {
    use crate::forecast::ForecastState;
    let model = crate::llm::model_name(&crate::llm::model()).to_string();
    egui::Frame::new().fill(theme::SURFACE).corner_radius(8).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("AI prediction").family(bold()).size(17.).color(theme::AI));
            ui.checkbox(&mut r.forecast.on, "Live")
                .on_hover_text("The AI forecasts every few rows from the readings so far. Playback waits while it thinks.");
        });
        if !r.forecast.on {
            ui.label(secondary("Live forecasts are off. Rule alerts still run."));
            return;
        }
        if r.cursor < r.baseline_rows() && r.forecast.items.is_empty() {
            let start = r.x[r.baseline_rows().saturating_sub(1)];
            ui.label(secondary(format!("Learning normal readings. Forecasts start at {}.", at(r, start))));
            return;
        }
        let now = r.x[r.cursor.saturating_sub(1).min(r.x.len() - 1)];
        if let Some(f) = r.forecast.latest() {
            let p = f.done().expect("latest is done");
            let (level, word) = match p.risk {
                Risk::Normal => (Level::Good, "No unusual pattern"),
                Risk::Watch => (Level::Warning, "Unusual pattern forming"),
                Risk::Likely => (Level::Critical, "Limit likely"),
            };
            theme::word(ui, level, word);
            ui.add(egui::Label::new(RichText::new(&p.prediction).size(16.).color(INK)).wrap());
            if let Some(eta) = p.eta {
                let left = f.x + eta - now;
                if left > 0. {
                    ui.label(RichText::new(format!("≈ {} to go", at(r, left))).family(bold()).size(20.).color(theme::AI));
                }
            }
            if !p.pattern.is_empty() {
                ui.add(egui::Label::new(secondary(format!("Pattern · {}", p.pattern))).wrap());
            }
            ui.label(secondary(format!("Forecast at {} · {}", at(r, f.x), crate::llm::model_name(&p.model))));
        }
        if r.forecast.busy() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(secondary(format!("{model} is reading the trend…")));
            });
        } else if let Some(ForecastState::Failed(e)) = r.forecast.items.last().map(|f| &f.state) {
            ui.label(secondary("AI unavailable. Rule alerts still run."));
            ui.collapsing("Connection details", |ui| {
                ui.label(e);
            });
        }
        // How early the AI was, compared with the rules and the limit.
        if let Some(flag) = r.forecast.first_flag() {
            let mut line = format!("AI flagged it at {}", at(r, flag.x));
            if let Some(a) = r.alerts.iter().find(|a| a.watch.is_some()).filter(|a| a.row > flag.row) {
                line.push_str(&format!(" · {} before the first rule alert", at(r, a.x - flag.x)));
            }
            if let Some(b) = r.alerts.iter().find(|a| a.watch.is_none()).filter(|b| b.row > flag.row) {
                line.push_str(&format!(" · {} before the limit", at(r, b.x - flag.x)));
            }
            ui.add_space(4.);
            ui.add(egui::Label::new(RichText::new(line).family(medium()).color(theme::AI)).wrap());
        }
        let done: Vec<_> = r.forecast.items.iter().filter_map(|f| f.done().map(|p| (f.x, p))).collect();
        if done.len() > 1 {
            egui::CollapsingHeader::new(format!("Forecast history ({})", done.len())).id_salt("forecasts").show(ui, |ui| {
                for (x, p) in done.iter().rev() {
                    ui.separator();
                    ui.label(secondary(format!("{} · {:?}", at(r, *x), p.risk)));
                    ui.add(egui::Label::new(&p.prediction).wrap());
                }
            });
        }
    });
}

fn alerts(ui: &mut Ui, r: &mut Replay) {
    if r.alerts.is_empty() {
        theme::word(ui, Level::Good, if r.cursor < r.baseline_rows() { "Learning normal readings" } else { "No alerts" });
        return;
    }
    let level = if r.recovered() { Level::Good } else { r.alerts.iter().map(|a| a.level).max().unwrap_or(Level::Warning) };
    let mut ask = None;
    egui::Frame::new().fill(theme::SURFACE).corner_radius(8).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let status = if r.recovered() {
            "Back in range"
        } else if r.finished() {
            "Run complete"
        } else {
            "Unusual readings"
        };
        theme::word(ui, level, &format!("Scenario · {status}"));
        ui.label(RichText::new(&r.setup.title).family(bold()).size(17.));
        ui.label(secondary(&r.setup.component));
        if matches!(r.setup.source, Source::Demo(_)) {
            ui.label(crate::scenarios::summary(r));
        }
        let a = &r.alerts[0];
        // The newest AI prediction wins; the straight-line estimate fills in until one arrives.
        let ai_prediction = r.alerts.iter().rev().find_map(|a| match &a.ai {
            AiState::Done { prediction, .. } if !prediction.trim().is_empty() => Some(prediction.clone()),
            _ => None,
        });
        match ai_prediction.filter(|_| !r.recovered()) {
            Some(p) => {
                theme::word(ui, Level::Warning, "Alert analysis · outlook");
                ui.label(p);
            }
            None => {
                if let Some(message) = crate::scenarios::prediction(r) {
                    theme::word(ui, Level::Warning, &message);
                }
            }
        }
        ui.add_space(4.);
        ui.label(RichText::new("First warning").family(medium()));
        ui.label(&a.trigger);
        match &a.ai {
            AiState::Done { title, summary, actions, pattern, model, .. } => {
                ui.label(RichText::new(format!("AI analysis · {title}")).family(medium()).color(ACCENT));
                if !model.is_empty() {
                    ui.label(secondary(format!("Written by {}", crate::llm::model_name(model))));
                }
                ui.label(summary);
                if !pattern.is_empty() {
                    ui.label(secondary(format!("Pattern · {pattern}")));
                }
                if !actions.is_empty() {
                    ui.collapsing("Suggested checks", |ui| {
                        for step in actions {
                            ui.label(format!("• {step}"));
                        }
                    });
                }
            }
            AiState::Failed(e) => {
                ui.label(secondary("AI unavailable. Local checks are still running."));
                ui.collapsing("Connection details", |ui| {
                    ui.label(e);
                });
                if ui.small_button("Retry analysis").clicked() {
                    ask = Some(0);
                }
            }
            AiState::Waiting | AiState::Writing => {
                ui.label(secondary(format!(
                    "{} is reviewing the first warning…",
                    crate::llm::model_name(&crate::llm::model())
                )));
            }
            AiState::NotSent => {
                if ui.button("Analyze with AI").clicked() {
                    ask = Some(0);
                }
            }
        }
        egui::CollapsingHeader::new(format!("Event history ({})", r.alerts.len())).id_salt("history").show(ui, |ui| {
            for (id, a) in r.alerts.iter().enumerate() {
                ui.separator();
                ui.label(secondary(format!("{:.1} {}", a.x, r.setup.x.label)));
                ui.label(&a.trigger);
                for t in &a.also {
                    ui.label(t);
                }
                if id > 0 {
                    match &a.ai {
                        AiState::Done { summary, actions, pattern, prediction, .. } => {
                            ui.label(summary);
                            if !pattern.is_empty() {
                                ui.label(secondary(format!("Pattern · {pattern}")));
                            }
                            if !prediction.is_empty() {
                                ui.label(secondary(format!("Prediction · {prediction}")));
                            }
                            for step in actions {
                                ui.label(step);
                            }
                        }
                        AiState::Waiting | AiState::Writing => {
                            ui.label(secondary("Analyzing…"));
                        }
                        _ => {
                            if ui.small_button("Analyze this event").clicked() {
                                ask = Some(id);
                            }
                        }
                    }
                }
            }
        });
    });
    if let Some(id) = ask {
        r.ask_ai(id);
    }
}

#[cfg(test)]
mod demo_ui {
    use super::*;
    #[test]
    fn popup_opens_analysis_and_shows_configured_model() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let case = crate::scenarios::Scenario::Wire;
        let mut r = Replay::new(case.setup(), case.data());
        r.run_to_end();
        r.alerts[0].ai = AiState::Done { title: "Wire vibration".into(), summary: "Example analysis".into(), actions: vec![], pattern: String::new(), prediction: String::new(), model: "test-model".into() };
        let mut state = State::default();
        state.replay = Some(r);
        let mut opened = false;
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(760., 800.))),
                    ..Default::default()
                },
                |ui| {
                    opened |= notice(ui.ctx(), &mut state);
                    if opened {
                        incident_panel(ui, &mut state);
                    }
                },
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect().center())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        frame(vec![]);
        let pos = frame(vec![]).iter().find(|(s, _)| s == "View analysis").unwrap().1;
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let result = frame(vec![]);
        for expected in ["Example analysis", "test-model", "Layer 3"] {
            assert!(result.iter().any(|(s, _)| s.contains(expected)), "{result:?}");
        }
        assert!(!result.iter().any(|(s, _)| s == "View analysis"));
    }
}

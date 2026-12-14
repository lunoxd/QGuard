mod ai;
mod chat;
mod findings;
mod forecast;
mod knowledge;
mod llm;
mod pages;
mod replay;
mod scenarios;
mod sim;
mod sound;
mod theme;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use eframe::egui::{self, Margin, RichText};

use sim::{MachineState, Sim, Stock, Verdict};
use theme::{INK, Level, SECONDARY, bold, medium};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Layers,
    Now,
    Line,
    Equipment,
    Testing,
    Scenarios,
}

struct QuantumGuard {
    sim: Sim,
    last_tick: Instant,
    last_frame: Instant,
    page: Page,
    layers: pages::layers::State,
    now: pages::overview::State,
    line: pages::production::State,
    equipment: pages::equipment::State,
    testing: pages::testing::State,
    replay: pages::simulation::State,
    analyst: ai::Analyst,
    chat: chat::Chat,
    /// Plant alerts already announced with a sound.
    heard: HashSet<String>,
    /// Scenario alerts already announced.
    heard_replay: usize,
    /// When the AI last started on a changed set of alerts.
    last_auto_ai: Option<Instant>,
}

impl QuantumGuard {
    fn new() -> Self {
        Self {
            sim: Sim::healthy(),
            last_tick: Instant::now(),
            last_frame: Instant::now(),
            page: Page::Layers,
            layers: Default::default(),
            now: Default::default(),
            line: Default::default(),
            equipment: Default::default(),
            testing: Default::default(),
            replay: Default::default(),
            analyst: Default::default(),
            chat: Default::default(),
            heard: HashSet::new(),
            heard_replay: 0,
            last_auto_ai: None,
        }
    }

    /// Sound for alerts that are new since the last frame.
    fn announce(&mut self, facts: &[findings::Finding]) {
        let key = |f: &findings::Finding| format!("{}:{:?}", f.key, f.level);
        let alerting: Vec<_> = facts.iter().filter(|f| f.level >= Level::Warning).collect();
        let mut loudest = alerting.iter().filter(|f| !self.heard.contains(&key(f))).map(|f| f.level).max();
        // Problems that clear and come back are announced again.
        self.heard = alerting.iter().map(|f| key(f)).collect();

        let replay_alerts = self.replay.replay.as_ref().map(|r| &r.alerts[..]).unwrap_or_default();
        if replay_alerts.len() < self.heard_replay {
            self.heard_replay = 0; // the run was reset or replaced
        }
        loudest = loudest.max(replay_alerts[self.heard_replay..].iter().map(|a| a.level).max());
        self.heard_replay = replay_alerts.len();

        if let Some(level) = loudest {
            sound::alert(level);
        }
    }

    /// Ask the AI again whenever the set of plant alerts changes, at most every 30 s.
    fn auto_analyse(&mut self, facts: &[findings::Finding], ctx: &egui::Context) {
        if self.analyst.busy() || !facts.iter().any(|f| f.level >= Level::Warning) {
            return;
        }
        let set = findings::problem_set(facts);
        if self.analyst.current.as_ref().is_some_and(|a| a.problem_set == set) {
            return;
        }
        if self.last_auto_ai.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return;
        }
        self.last_auto_ai = Some(Instant::now());
        self.analyst.start(&self.sim, ctx);
    }

    /// Advance the simulated plant in whole seconds of wall-clock time.
    fn tick(&mut self) {
        let mut steps = 0;
        while self.last_tick.elapsed() >= Duration::from_secs(1) {
            self.last_tick += Duration::from_secs(1);
            if steps < 600 {
                self.sim.step();
            }
            steps += 1;
        }
    }

    /// Sidebar entry: big name, and a count only when something needs attention.
    fn nav(&mut self, ui: &mut egui::Ui, page: Page, name: &str, count: usize, level: Level) {
        let selected = self.page == page;
        let fill = if selected { theme::SURFACE } else { egui::Color32::TRANSPARENT };
        let resp = egui::Frame::new()
            .fill(fill)
            .corner_radius(8)
            .inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 8 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let family = if selected { bold() } else { medium() };
                    ui.label(RichText::new(name).family(family).size(18.0).color(if selected { INK } else { SECONDARY }));
                    if count > 0 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(count.to_string()).family(bold()).size(17.0).color(level.color()));
                        });
                    }
                });
            })
            .response;
        let resp = ui.interact(resp.rect, ui.scope_id().with(("nav", name)), egui::Sense::click());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.page = page;
            if ui.ctx().content_rect().width() < 1040.0 {
                self.chat.open = false;
            }
        }
    }
}

impl eframe::App for QuantumGuard {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render(ui);
    }
}

impl QuantumGuard {
    fn render(&mut self, ui: &mut egui::Ui) {
        self.tick();
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.5);
        self.last_frame = Instant::now();
        self.replay.update(dt, ui.ctx());

        if pages::simulation::notice(ui.ctx(), &mut self.replay) {
            self.page = Page::Now;
            self.chat.open = false;
        }
        self.analyst.poll();
        self.chat.poll();
        // ⌘K opens or closes the assistant.
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            self.chat.open = !self.chat.open;
        }
        let width = ui.available_width();

        let facts = findings::detect(&self.sim);
        self.announce(&facts);
        if !cfg!(test) {
            self.auto_analyse(&facts, ui.ctx());
        }

        // Counts for the sidebar.
        let problems = facts.iter().filter(|f| f.level >= Level::Warning).count();
        let line_issues = self.sim.materials.iter().filter(|m| m.stock() <= Stock::Short).count()
            + self
                .sim
                .coverage
                .iter()
                .filter(|c| self.sim.staff.iter().filter(|s| s.area == c.area && s.attendance.on_site()).count() < c.required)
                .count();
        let equipment_issues =
            self.sim.machines.iter().filter(|m| matches!(m.state(), MachineState::Fault | MachineState::Warning)).count();
        let in_test = self.sim.qpus.iter().filter(|q| q.verdict == Verdict::Testing).count();
        let incident = self.replay.replay.as_ref().is_some_and(|r| !r.alerts.is_empty() && !r.recovered());
        let alert_count = problems + usize::from(incident);

        egui::Panel::left("nav")
            .exact_size(if width < 1100.0 { 184.0 } else { 204.0 })
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::SIDEBAR).inner_margin(Margin { left: 12, right: 12, top: 14, bottom: 12 }))
            .show(ui, |ui| {
                ui.label(RichText::new("QuantumGuard").family(bold()).size(18.0).color(INK));
                ui.label(theme::secondary("Demo").size(13.));
                if incident {
                    theme::word(ui, Level::Warning, "Scenario alert");
                } else if problems == 0 {
                    theme::word(ui, Level::Good, "Plant healthy");
                } else {
                    ui.label(theme::secondary("Simulated plant"));
                }
                ui.add_space(10.0);
                self.nav(ui, Page::Layers, "Layers", 0, Level::Neutral);
                self.nav(ui, Page::Now, "Alerts", alert_count, Level::Critical);
                self.nav(ui, Page::Line, "Production", line_issues, Level::Warning);
                self.nav(ui, Page::Equipment, "Machines", equipment_issues, Level::Warning);
                self.nav(ui, Page::Testing, "QPU tests", in_test, Level::Neutral);
                self.nav(ui, Page::Scenarios, "Scenarios", 0, Level::Warning);
                ui.add_space(16.0);
                let ask = if self.chat.open { "Close AI" } else { "Ask AI  ⌘K" };
                if ui.add_sized([ui.available_width(), 34.0], egui::Button::new(RichText::new(ask).family(medium()))).clicked() {
                    self.chat.open = !self.chat.open;
                }
                ui.add_space(6.0);
                let mut sounds = !sound::muted();
                if ui.checkbox(&mut sounds, "Alert sounds").changed() {
                    sound::set_muted(!sounds);
                    if sounds {
                        sound::preview();
                    }
                }

                if ui.available_height() >= 56. {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        pages::model_picker(ui, "sidebar", ui.available_width() - 8.);
                        ui.label(theme::secondary("AI model").size(13.));
                    });
                }
            });

        if self.chat.open && width < 1040.0 {
            egui::CentralPanel::default().show(ui, |ui| {
                if let Some(q) = ask_panel(ui, &mut self.chat) {
                    let snap = chat::snapshot(&self.sim, self.analyst.current.as_ref(), self.replay.replay.as_ref());
                    self.chat.ask(q, snap, ui.ctx());
                }
            });
            return;
        }
        if self.chat.open {
            let snap_sim = &self.sim;
            let analysis = self.analyst.current.as_ref();
            let replay = self.replay.replay.as_ref();
            egui::Panel::right("ask")
                .default_size(if width < 1100.0 { 300.0 } else { 360.0 })
                .size_range(300.0..=(width - 720.0).min(520.0))
                .resizable(true)
                .frame(egui::Frame::new().fill(theme::SURFACE).inner_margin(Margin::same(18)))
                .show(ui, |ui| {
                    if let Some(q) = ask_panel(ui, &mut self.chat) {
                        let snap = chat::snapshot(snap_sim, analysis, replay);
                        self.chat.ask(q, snap, ui.ctx());
                    }
                });
        }

        // Tighter margins when the window is small.
        let pad = if ui.available_width() < 870.0 { 16 } else { 28 };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin { left: pad, right: pad, top: 26, bottom: 18 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(self.page as u8).auto_shrink(false).show(ui, |ui| {
                    ui.set_width(ui.available_width().min(1280.0));
                    match self.page {
                        Page::Layers => pages::layers::show(ui, &self.sim, &mut self.layers),
                        Page::Now => {
                            pages::simulation::incident_panel(ui,&mut self.replay);
                            match pages::overview::show(ui, &self.sim, &self.analyst, &mut self.now) {
                                pages::overview::Action::Analyse => self.analyst.start(&self.sim,ui.ctx()),
                                pages::overview::Action::Open(layer,id) => {
                                    self.layers.select(layer,&id);
                                    self.page=Page::Layers;
                                    ui.ctx().request_repaint();
                                }
                                pages::overview::Action::None => {}
                            }
                        }
                        Page::Line => pages::production::show(ui, &self.sim, &mut self.line),
                        Page::Equipment => pages::equipment::show(ui, &self.sim, &mut self.equipment),
                        Page::Testing => pages::testing::show(ui, &self.sim, &mut self.testing),
                        Page::Scenarios => {
                            if pages::simulation::show(ui, &mut self.replay) {
                                self.chat.open=true;
                                if !self.chat.busy() {
                                    let snap=chat::snapshot(&self.sim,self.analyst.current.as_ref(),self.replay.replay.as_ref());
                                    self.chat.ask("Explain only the selected scenario run so far. What changed first, what is the current state, and what should I check next?".into(),snap,ui.ctx());
                                }
                            }
                        }
                    }
                });
            });
    }
}

fn main() -> eframe::Result {
    let _ = dotenvy::dotenv();
    // Launched from Finder the working folder is "/", so also read the per-user settings file.
    if let Some(home) = std::env::var_os("HOME") {
        let _ = dotenvy::from_path(std::path::Path::new(&home).join("Library/Application Support/QuantumGuard/.env"));
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("QuantumGuard")
        .with_inner_size([1200.0, 780.0])
        .with_min_inner_size([760.0, 520.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }

    eframe::run_native(
        "QuantumGuard",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            let mut app = QuantumGuard::new();
            if std::env::args().any(|arg| arg == "--warming" || arg == "--demo") {
                app.page = Page::Scenarios;
                app.replay.start_heat_example(&cc.egui_ctx, std::env::args().any(|arg| arg == "--warming"));
            }
            Ok(Box::new(app))
        }),
    )
}

/// The assistant panel. Returns a question when one is sent.
fn ask_panel(ui: &mut egui::Ui, chat: &mut chat::Chat) -> Option<String> {
    let mut send = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Ask AI").family(bold()).size(22.0).color(INK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !chat.turns.is_empty() && ui.small_button("Clear").clicked() {
                chat.turns.clear();
            }
        });
    });
    ui.label(RichText::new("Answers use what QuantumGuard sees right now.").color(SECONDARY));
    ui.add_space(10.0);

    // Input pinned to the bottom, conversation above it.
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.horizontal(|ui| {
            let busy = chat.busy();
            let box_w = ui.available_width() - 90.0;
            let edit = ui.add_sized(
                [box_w.max(120.0), 34.0],
                egui::TextEdit::singleline(&mut chat.input).hint_text("What's going on with bench 2?"),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(!busy, egui::Button::new("Send")).clicked() || enter) && !busy {
                send = Some(std::mem::take(&mut chat.input));
                edit.request_focus();
            }
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            if chat.turns.is_empty() {
                ui.label(RichText::new("Try asking").color(SECONDARY));
                for q in chat::STARTERS {
                    if ui.add(egui::Button::new(q).wrap()).clicked() && !chat.busy() {
                        send = Some(q.to_string());
                    }
                }
            }
            for t in &chat.turns {
                ui.add_space(6.0);
                if t.from_user {
                    ui.add(egui::Label::new(RichText::new(&t.text).family(medium()).color(INK)).wrap());
                } else {
                    egui::Frame::new().fill(theme::BG).corner_radius(8).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(&t.text).color(INK)).wrap());
                    });
                }
            }
            if chat.busy() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Looking at the line…").color(SECONDARY));
                });
            }
        });
    });
    send
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn navigation_and_chat_stay_inside_window() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = QuantumGuard::new();
        app.analyst.current =
            Some(ai::Analysis { cards: vec![], made_at: "12:00".into(), source: ai::Source::Ai, problem_set: vec![] });
        let mut clipped = vec![];
        for (width, height) in [(1200., 780.), (1040., 560.), (760., 520.), (1440., 900.)] {
            for open in [false, true] {
                app.chat.open = open;
                for page in [Page::Layers, Page::Line, Page::Equipment, Page::Now, Page::Testing, Page::Scenarios] {
                    app.page = page;
                    let mut out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
                            ..Default::default()
                        },
                        |ui| app.render(ui),
                    );
                    out.textures_delta.clear();
                    for item in out.shapes {
                        if let egui::Shape::Text(t) = item.shape {
                            let bounds = t.visual_bounding_rect();
                            if bounds.right() > item.clip_rect.right() + 2. || bounds.left() < item.clip_rect.left() - 2. {
                                clipped.push((width, open, t.galley.text().to_owned()));
                            }
                        }
                    }
                }
            }
        }
        assert!(clipped.is_empty(), "{clipped:?}");
    }
    #[test]
    fn prediction_opens_the_right_machine() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = QuantumGuard::new();
        app.sim = Sim::new();
        app.page = Page::Now;
        app.analyst.current =
            Some(ai::Analysis { cards: vec![], made_at: "12:00".into(), source: ai::Source::Ai, problem_set: vec![] });
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 1000.))),
                    events,
                    ..Default::default()
                },
                |ui| app.render(ui),
            );
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .filter_map(|item| {
                    if let egui::Shape::Text(t) = item.shape {
                        Some((t.galley.text().to_owned(), t.visual_bounding_rect().center()))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        for label in ["Compressor CMP-02", "Open Layer 4", "CMP-01"] {
            let labels = frame(vec![]);
            let pos =
                labels.iter().find(|(text, _)| text.contains(label)).unwrap_or_else(|| panic!("Missing {label} in {labels:?}")).1;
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
            if label == "Open Layer 4" {
                assert!(frame(vec![]).iter().any(|(s, _)| s.contains("Pulse-tube compressor 2")));
            }
        }
        assert!(frame(vec![]).iter().any(|(s, _)| s.contains("Pulse-tube compressor 1")));
    }
}

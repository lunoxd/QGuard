mod ai;
mod findings;
mod knowledge;
mod llm;
mod pages;
mod replay;
mod sim;
mod theme;

use std::time::{Duration, Instant};

use eframe::egui::{self, Margin, RichText};

use sim::{MachineState, Sim, Stock, Verdict};
use theme::{bold, medium, Level, INK, SECONDARY};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Now,
    Line,
    Equipment,
    Testing,
    Replay,
}

struct QGuard {
    sim: Sim,
    last_tick: Instant,
    last_frame: Instant,
    page: Page,
    now: pages::overview::State,
    line: pages::production::State,
    equipment: pages::equipment::State,
    testing: pages::testing::State,
    replay: pages::simulation::State,
    analyst: ai::Analyst,
    ai_ready: bool,
}

impl QGuard {
    fn new() -> Self {
        Self {
            sim: Sim::new(),
            last_tick: Instant::now(),
            last_frame: Instant::now(),
            page: Page::Now,
            now: Default::default(),
            line: Default::default(),
            equipment: Default::default(),
            testing: Default::default(),
            replay: Default::default(),
            analyst: Default::default(),
            ai_ready: llm::LlmConfig::from_env().is_ok(),
        }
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
            .inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 10 })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let family = if selected { bold() } else { medium() };
                    ui.label(RichText::new(name).family(family).size(21.0).color(if selected { INK } else { SECONDARY }));
                    if count > 0 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(count.to_string()).family(bold()).size(19.0).color(level.color()));
                        });
                    }
                });
            })
            .response;
        let resp = ui.interact(resp.rect, ui.scope_id().with(("nav", name)), egui::Sense::click());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.page = page;
        }
    }
}

impl eframe::App for QGuard {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.tick();
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.5);
        self.last_frame = Instant::now();
        self.replay.update(dt, ui.ctx());

        // First check as soon as the app opens; afterwards on request.
        if self.analyst.current.is_none() && !self.analyst.busy() {
            self.analyst.start(&self.sim, ui.ctx());
        }
        self.analyst.poll();

        // Counts for the sidebar.
        let problems = findings::detect(&self.sim).iter().filter(|f| !f.watch && f.level >= Level::Warning).count();
        let line_issues = self.sim.materials.iter().filter(|m| m.stock() <= Stock::Short).count()
            + self
                .sim
                .coverage
                .iter()
                .filter(|c| self.sim.staff.iter().filter(|s| s.area == c.area && s.attendance.on_site()).count() < c.required)
                .count();
        let equipment_issues = self
            .sim
            .machines
            .iter()
            .filter(|m| matches!(m.state(), MachineState::Fault | MachineState::Warning))
            .count();
        let in_test = self.sim.qpus.iter().filter(|q| q.verdict == Verdict::Testing).count();
        let replay_alerts = self.replay.replay.as_ref().map_or(0, |r| r.alerts.len());

        egui::Panel::left("nav")
            .exact_size(250.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::SIDEBAR).inner_margin(Margin { left: 16, right: 16, top: 28, bottom: 20 }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new("QGuard").family(bold()).size(30.0).color(INK));
                });
                ui.add_space(28.0);
                self.nav(ui, Page::Now, "Now", problems, Level::Critical);
                self.nav(ui, Page::Line, "Line", line_issues, Level::Warning);
                self.nav(ui, Page::Equipment, "Equipment", equipment_issues, Level::Warning);
                self.nav(ui, Page::Testing, "Testing", in_test, Level::Neutral);
                self.nav(ui, Page::Replay, "Replay", replay_alerts, Level::Warning);

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            if !self.ai_ready {
                                ui.label(RichText::new("AI not set up").color(theme::WARNING));
                            }
                            ui.label(RichText::new(chrono::Local::now().format("%H:%M").to_string()).family(bold()).size(26.0).color(INK));
                            ui.label(RichText::new(chrono::Local::now().format("%A %d %B").to_string()).color(SECONDARY));
                        });
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin { left: 44, right: 44, top: 36, bottom: 24 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(1280.0);
                    match self.page {
                        Page::Now => {
                            if let pages::overview::Action::Analyse = pages::overview::show(ui, &self.sim, &self.analyst, &mut self.now) {
                                self.analyst.start(&self.sim, ui.ctx());
                            }
                        }
                        Page::Line => pages::production::show(ui, &self.sim, &mut self.line),
                        Page::Equipment => pages::equipment::show(ui, &self.sim, &mut self.equipment),
                        Page::Testing => pages::testing::show(ui, &self.sim, &mut self.testing),
                        Page::Replay => pages::simulation::show(ui, &mut self.replay),
                    }
                });
            });
    }
}

fn main() -> eframe::Result {
    let _ = dotenvy::dotenv();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("QGuard")
        .with_inner_size([1440.0, 920.0])
        .with_min_inner_size([1180.0, 760.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }

    eframe::run_native(
        "QGuard",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(QGuard::new()))
        }),
    )
}

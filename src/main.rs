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
use theme::{Level, MUTED, TEXT};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Components,
    Production,
    Machines,
    Testing,
    Simulation,
}

struct QGuard {
    sim: Sim,
    last_tick: Instant,
    page: Page,
    production: pages::production::State,
    machines: pages::machines::State,
    testing: pages::testing::State,
    analyst: ai::Analyst,
    simulation: pages::simulation::State,
    components: pages::components::State,
    last_frame: Instant,
    /// Rapid Router model id, when Rapid Router is set up.
    model: Option<String>,
}

impl QGuard {
    fn new() -> Self {
        Self {
            sim: Sim::new(),
            last_tick: Instant::now(),
            page: Page::Overview,
            production: Default::default(),
            machines: Default::default(),
            testing: Default::default(),
            analyst: Default::default(),
            simulation: Default::default(),
            components: Default::default(),
            last_frame: Instant::now(),
            model: llm::LlmConfig::from_env().ok().map(|c| c.model),
        }
    }

    /// Advance the simulation in whole seconds of wall-clock time.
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

    fn nav_item(&mut self, ui: &mut egui::Ui, page: Page, title: &str, alert: Option<(Level, String)>) {
        let selected = self.page == page;
        let resp = ui.add_sized(
            [ui.available_width(), 34.0],
            egui::Button::selectable(selected, RichText::new(title).size(15.0)),
        );
        if resp.clicked() {
            self.page = page;
        }
        if let Some((level, text)) = alert {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(level.icon()).small().color(level.color()));
                ui.label(RichText::new(text).small().color(MUTED));
            });
        }
        ui.add_space(6.0);
    }
}

impl eframe::App for QGuard {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.tick();
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.5);
        self.last_frame = Instant::now();
        self.simulation.update(dt, ui.ctx());

        // First analysis as soon as the app opens; afterwards only on request.
        if self.analyst.current.is_none() && !self.analyst.busy() {
            self.analyst.start(&self.sim, ui.ctx());
        }
        self.analyst.poll(self.model.as_deref().unwrap_or(""));
        let overview_issue = {
            let n = findings::detect(&self.sim)
                .iter()
                .filter(|f| !f.watch && f.level >= Level::Warning)
                .count();
            Some(if n == 0 {
                (Level::Good, "No problems".to_string())
            } else {
                (Level::Critical, format!("{n} problems now"))
            })
        };

        // One-line alerts under each nav item, so problems show on every page.
        let materials_issue = {
            let n = self.sim.materials.iter().filter(|m| m.stock() <= Stock::Short).count();
            let absent = self.sim.staff.iter().filter(|s| !s.attendance.on_site()).count();
            Some(if n > 0 {
                (Level::Critical, format!("{n} materials short, {absent} staff away"))
            } else {
                (Level::Good, format!("Materials ready, {absent} staff away"))
            })
        };
        let machine_issue = {
            let faults = self.sim.machines.iter().filter(|m| m.state() == MachineState::Fault).count();
            let warns = self.sim.machines.iter().filter(|m| m.state() == MachineState::Warning).count();
            Some(match (faults, warns) {
                (0, 0) => (Level::Good, "All in range".to_string()),
                (0, w) => (Level::Warning, format!("{w} out of range")),
                (f, _) => (Level::Critical, format!("{f} in fault")),
            })
        };
        let test_issue = {
            let n = self.sim.qpus.iter().filter(|q| q.verdict == Verdict::Testing).count();
            Some((Level::Neutral, format!("{n} QPUs in test")))
        };

        egui::Panel::left("nav")
            .exact_size(232.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(Margin { left: 16, right: 16, top: 22, bottom: 16 }),
            )
            .show(ui, |ui| {
                ui.label(RichText::new("QGuard").size(22.0).strong().color(theme::GOLD));
                ui.label(RichText::new("QPU production line").color(MUTED));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(chrono::Local::now().format("%a %d %b · %H:%M:%S").to_string())
                        .small()
                        .color(MUTED),
                );
                ui.add_space(24.0);

                self.nav_item(ui, Page::Overview, "Overview", overview_issue);
                let stack_issue = {
                    let bad = self
                        .sim
                        .machines
                        .iter()
                        .filter(|m| m.component != sim::Component::Fab)
                        .filter(|m| matches!(m.state(), MachineState::Fault | MachineState::Warning))
                        .count();
                    Some(if bad == 0 {
                        (Level::Good, "Both benches in range".to_string())
                    } else {
                        (Level::Warning, format!("{bad} parts need attention"))
                    })
                };
                self.nav_item(ui, Page::Components, "Components", stack_issue);
                self.nav_item(ui, Page::Production, "Production", materials_issue);
                self.nav_item(ui, Page::Machines, "Machines", machine_issue);
                self.nav_item(ui, Page::Testing, "QPU testing", test_issue);
                let sim_line = Some(self.simulation.summary());
                self.nav_item(ui, Page::Simulation, "Simulation", sim_line);

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.label(
                        RichText::new("All plant data is simulated.").small().color(MUTED),
                    );
                    let (level, text) = match &self.model {
                        Some(m) => (Level::Good, format!("AI: {m} via Rapid Router")),
                        None => (Level::Neutral, "Rapid Router not set up".to_string()),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(level.icon()).small().color(level.color()));
                        ui.label(RichText::new(text).small().color(TEXT));
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin::same(28)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(1400.0);
                    match self.page {
                        Page::Overview => {
                            match pages::overview::show(ui, &self.sim, &self.analyst, self.model.as_deref()) {
                                pages::overview::Action::Analyse => self.analyst.start(&self.sim, ui.ctx()),
                                pages::overview::Action::OpenMachine(i) => {
                                    self.machines.selected = i;
                                    self.page = Page::Machines;
                                }
                                pages::overview::Action::None => {}
                            }
                        }
                        Page::Components => pages::components::show(ui, &self.sim, &mut self.components),
                        Page::Production => pages::production::show(ui, &self.sim, &mut self.production),
                        Page::Machines => pages::machines::show(ui, &self.sim, &mut self.machines),
                        Page::Testing => pages::testing::show(ui, &self.sim, &mut self.testing),
                        Page::Simulation => pages::simulation::show(ui, &mut self.simulation),
                    }
                });
            });
    }
}

fn main() -> eframe::Result {
    let _ = dotenvy::dotenv();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("QGuard")
        .with_inner_size([1380.0, 880.0])
        .with_min_inner_size([1120.0, 720.0]);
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

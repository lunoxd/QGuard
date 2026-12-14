//! Operational layers of the simulated line. Each asset has one primary layer.
use crate::findings::{self, Finding};
use crate::sim::{Machine, Material, Metric, Sim, Stock, Verdict};
use crate::theme::{self, Level, secondary};
use eframe::egui::{self, RichText, Ui};

pub struct State {
    layer: usize,
    machine: Option<&'static str>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            layer: 2,
            machine: None,
        }
    }
}

pub struct Layer {
    pub name: &'static str,
    purpose: &'static str,
    pub assets: &'static [&'static str],
    pub inputs: &'static [&'static str],
}

pub const LAYERS: [Layer; 5] = [
    Layer {
        name: "Wafer prep",
        purpose: "Check cleanroom conditions and pattern the wafer.",
        assets: &["CLN-01", "EBL-01"],
        inputs: &[
            "Silicon wafers",
            "Sapphire wafers",
            "E-beam resist ZEP520A",
            "PMMA A4 resist",
            "Isopropanol",
        ],
    },
    Layer {
        name: "Films & etch",
        purpose: "Monitor metal deposition, junction formation and etching.",
        assets: &["SPT-01", "EVP-01", "ICP-01"],
        inputs: &[
            "Niobium sputter target",
            "Tantalum sputter target",
            "Aluminium pellets",
            "Oxygen, junction grade",
            "Buffered oxide etch",
        ],
    },
    Layer {
        name: "Assembly",
        purpose: "Cut the wafer into dies, bond the chips and prepare packages for testing.",
        assets: &["DCR-01", "FCB-01"],
        inputs: &["Indium bump-bond wire", "OFHC copper sample holders"],
    },
    Layer {
        name: "Cryogenics",
        purpose: "Check cooling and vacuum conditions on both test benches.",
        assets: &["DR-01", "CMP-01", "DR-02", "CMP-02"],
        inputs: &["Liquid helium-4", "Helium-3 mixture"],
    },
    Layer {
        name: "QPU tests",
        purpose: "Monitor control signals, readout and qubit health. Open Testing for individual serial numbers and pass criteria.",
        assets: &["CTL-01", "AMP-01", "QPU-B1", "CTL-02", "AMP-02", "QPU-B2"],
        inputs: &["NbTi superconducting coax", "Cryogenic attenuators"],
    },
];

impl Layer {
    fn machines<'a>(&'a self, sim: &'a Sim) -> impl Iterator<Item = &'a Machine> {
        sim.machines.iter().filter(|m| self.assets.contains(&m.id))
    }
    fn materials<'a>(&'a self, sim: &'a Sim) -> impl Iterator<Item = &'a Material> {
        sim.materials
            .iter()
            .filter(|m| self.inputs.contains(&m.name))
    }
}

// Group consecutive out-of-range samples. An open excursion is already
// represented by an active finding, so only return completed excursions.
fn recoveries(x: &Metric) -> Vec<(f64, f64, f64)> {
    let mut events = Vec::new();
    let mut open: Option<(f64, f64)> = None;
    let distance = |v: f64| (v - x.hi).max(x.lo - v);
    for &[t, v] in &x.history {
        if distance(v) > 0.0 {
            let (_, worst) = open.get_or_insert((t, v));
            if distance(v) > distance(*worst) {
                *worst = v;
            }
        } else if let Some((start, worst)) = open.take() {
            events.push((start, t, worst));
        }
    }
    events
}

pub fn recent(sim: &Sim, layer: &Layer) -> Vec<String> {
    let mut events = vec![];
    for m in layer.machines(sim).filter(|m| !m.maintenance) {
        for x in &m.metrics {
            for (start, end, worst) in recoveries(x) {
                let prefix = if x.history.front().is_some_and(|p| p[0] == start) {
                    "at least "
                } else {
                    ""
                };
                events.push((end,format!("{} · {} returned to range {:.0} s ago after {prefix}{:.0} s outside limits. Worst reading {} (range {} to {}).",
                    m.id,x.label,sim.t-end,end-start,x.fmt(worst),x.fmt(x.lo),x.fmt(x.hi))));
            }
        }
    }
    events.sort_by(|a, b| b.0.total_cmp(&a.0));
    events.into_iter().map(|(_, s)| s).collect()
}

fn status(m: &Machine, facts: &[Finding]) -> (Level, &'static str) {
    if m.maintenance {
        return (Level::Neutral, "Maintenance");
    }
    let level = m.state().level();
    if level >= Level::Warning {
        return (level, "Out of range");
    }
    if facts.iter().any(|f| f.watch && f.equipment == m.id) {
        return (Level::Warning, "Watch");
    }
    (Level::Good, "In range")
}

pub fn show(ui: &mut Ui, sim: &Sim, state: &mut State) {
    let facts = findings::detect(sim);
    theme::title(ui, "Assembly & testing");
    if ui.available_width() < 805. {
        egui::ComboBox::from_id_salt("layer_picker")
            .width(ui.available_width())
            .selected_text(format!(
                "Layer {} · {}",
                state.layer + 1,
                LAYERS[state.layer].name
            ))
            .show_ui(ui, |ui| {
                for (i, l) in LAYERS.iter().enumerate() {
                    if ui
                        .selectable_value(
                            &mut state.layer,
                            i,
                            format!("Layer {} · {}", i + 1, l.name),
                        )
                        .changed()
                    {
                        state.machine = None;
                    }
                }
            });
    } else {
        ui.columns(5, |cells| {
            for (i, l) in LAYERS.iter().enumerate() {
                let cell = &mut cells[i];
                let level = l
                    .machines(sim)
                    .map(|m| status(m, &facts).0)
                    .chain(l.materials(sim).map(|m| m.stock().level()))
                    .max()
                    .unwrap_or(Level::Good);
                let selected = i == state.layer;
                let response = theme::row(cell, level, selected, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.label(RichText::new(format!("Layer {}", i + 1)).size(14.).color(
                        if selected {
                            theme::ACCENT
                        } else {
                            theme::SECONDARY
                        },
                    ));
                    ui.label(RichText::new(l.name).family(theme::bold()).size(16.));
                });
                if selected {
                    cell.painter().rect_stroke(
                        response.rect,
                        6,
                        egui::Stroke::new(1.5, theme::ACCENT),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    state.layer = i;
                    state.machine = None;
                }
            }
        });
    }
    let l = &LAYERS[state.layer];
    ui.label(secondary(l.purpose));
    ui.add_space(8.);
    let alerts: Vec<_> = facts
        .iter()
        .filter(|f| f.metric_ref.is_some() && l.assets.contains(&f.equipment.as_str()))
        .collect();
    let mut materials: Vec<_> = l.materials(sim).collect();
    materials.sort_by_key(|m| m.stock());
    let shortages = materials
        .iter()
        .filter(|m| m.stock() <= Stock::Short)
        .count();
    if state.layer == 4 {
        let count = |v| sim.qpus.iter().filter(|q| q.verdict == v).count();
        ui.label(format!(
            "{} in test   ·   {} passed   ·   {} failed",
            count(Verdict::Testing),
            count(Verdict::Pass),
            count(Verdict::Fail)
        ));
    }
    ui.push_id(state.layer, |ui| {
        if let Some(first) = alerts.first() {
            let title = if first.watch {
                "Early warning"
            } else {
                "Outside limits"
            };
            theme::word(ui, first.level, &format!("{title} · {}", first.equipment));
            ui.label(&first.text);
            if alerts.len() > 1 {
                ui.collapsing(format!("{} more sensor alerts", alerts.len() - 1), |ui| {
                    for f in &alerts[1..] {
                        ui.label(&f.text);
                    }
                });
            }
        }
        for m in materials.iter().take(shortages) {
            theme::word(
                ui,
                m.stock().level(),
                &format!("{} · short by {} {}", m.name, m.needed - m.on_hand, m.unit),
            );
        }
        ui.add_space(8.);
        theme::split(
            ui,
            0.5,
            |ui| {
                theme::section(ui, "Equipment");
                for m in l.machines(sim) {
                    let (level, label) = status(m, &facts);
                    let open = state.machine == Some(m.id);
                    if theme::row(ui, level, open, |ui| {
                        theme::row_head(ui, m.name, 16., level, label);
                        let x = m.headline();
                        let value = if m.maintenance {
                            "Unavailable".into()
                        } else {
                            format!("{} {}", x.label, x.fmt(x.value))
                        };
                        ui.label(secondary(format!("{} · {value}", m.id)));
                        ui.label(
                            RichText::new(if open {
                                "Hide readings"
                            } else {
                                "Show readings"
                            })
                            .size(14.)
                            .color(theme::ACCENT),
                        );
                    })
                    .clicked()
                    {
                        state.machine = if open { None } else { Some(m.id) };
                    }
                    if open {
                        super::equipment::detail(ui, m, sim.t);
                    }
                }
            },
            |ui| {
                theme::section(ui, "Materials");
                for m in materials
                    .iter()
                    .take_while(|m| m.stock() != Stock::Available)
                {
                    let stock = m.stock();
                    egui::Frame::new()
                        .fill(theme::SURFACE)
                        .corner_radius(6)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            theme::row_head(ui, m.name, 16., stock.level(), stock.label());
                            ui.label(secondary(format!(
                                "{} {} available · {} {} needed",
                                m.on_hand, m.unit, m.needed, m.unit
                            )));
                        });
                }
                ui.collapsing(
                    format!("All materials and deliveries ({})", materials.len()),
                    |ui| {
                        for m in &materials {
                            ui.label(RichText::new(m.name).family(theme::medium()));
                            ui.label(secondary(m.spec));
                            ui.label(format!(
                                "{} {} available · {} {} needed",
                                m.on_hand, m.unit, m.needed, m.unit
                            ));
                            ui.label(secondary(format!(
                                "Reorder at {} {} · Delivery {}",
                                m.reorder_at,
                                m.unit,
                                m.next_delivery.unwrap_or("unscheduled")
                            )));
                            ui.separator();
                        }
                    },
                );
                ui.add_space(10.);
                let events = recent(sim, l);
                egui::CollapsingHeader::new(format!(
                    "Recovered in the last 10 min ({})",
                    events.len()
                ))
                .id_salt("recoveries")
                .show(ui, |ui| {
                    if events.is_empty() {
                        ui.label(secondary("No readings returned to range in this window."));
                    }
                    for e in events {
                        ui.label(e);
                    }
                });
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compressor_warning_becomes_an_active_breach() {
        let mut sim = Sim::new();
        let id = "CMP-02/Cooling water out";
        assert!(
            findings::detect(&sim)
                .iter()
                .any(|f| f.key == format!("watch:{id}"))
        );
        for _ in 0..600 {
            sim.step();
        }
        assert!(
            findings::detect(&sim)
                .iter()
                .any(|f| f.key == format!("metric:{id}"))
        );
    }

    #[test]
    fn renders_each_layer_at_both_layout_widths() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let sim = Sim::new();
        for width in [480., 1100.] {
            for layer in 0..LAYERS.len() {
                let mut state = State {
                    layer,
                    machine: None,
                };
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.),
                    )),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| show(ui, &sim, &mut state));
                output.textures_delta.clear();
                assert!(!output.shapes.is_empty());
                assert!(state.machine.is_none());
            }
        }
    }

    #[test]
    fn layers_cover_inventory_and_monitors_once() {
        let sim = Sim::new();
        for m in &sim.machines {
            assert_eq!(
                LAYERS.iter().filter(|l| l.assets.contains(&m.id)).count(),
                1,
                "{}",
                m.id
            );
        }
        for m in &sim.materials {
            assert_eq!(
                LAYERS.iter().filter(|l| l.inputs.contains(&m.name)).count(),
                1,
                "{}",
                m.name
            );
        }
        for l in LAYERS {
            assert_eq!(l.machines(&sim).count(), l.assets.len());
            assert_eq!(l.materials(&sim).count(), l.inputs.len());
        }
    }
    #[test]
    fn only_closed_excursions_are_reported() {
        let mut sim = Sim::new();
        let x = &mut sim.machines[0].metrics[0];
        let (lo, hi) = (x.lo, x.hi);
        x.history = [
            [0., lo],
            [1., lo - 1.],
            [2., lo - 2.],
            [3., lo],
            [4., hi + 1.],
            [5., hi],
            [6., hi + 2.],
        ]
        .into();
        assert_eq!(recoveries(x), vec![(1., 3., lo - 2.), (4., 5., hi + 1.)]);
    }
}

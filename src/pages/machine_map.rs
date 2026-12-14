//! Compact, selectable machine drawings. Each bench has its own row.
use super::layers::{Layer, status};
use crate::{findings::Finding, sim::Sim, theme};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Ui, vec2};

pub fn name(id: &str) -> &'static str {
    match id.split('-').next().unwrap_or_default() {
        "CLN" => "Clean room",
        "EBL" => "Pattern writer",
        "SPT" => "Metal coater",
        "EVP" => "Evaporator",
        "ICP" => "Etcher",
        "DCR" => "Wafer saw",
        "FCB" => "Chip bonder",
        "WB" => "Wire bonder",
        "VNA" => "Signal tester",
        "CMP" => "Compressor",
        "DR" => "Fridge",
        "CTL" => "Controller",
        "AMP" => "Amplifier",
        "QPU" => "QPU",
        _ => "Machine",
    }
}

pub fn show(ui: &mut Ui, layer: &Layer, sim: &Sim, facts: &[Finding], selected: &mut Option<&'static str>) {
    let benches = layer.assets.len() > 3;
    let n = if benches { layer.assets.len() / 2 } else { layer.assets.len() };
    for (index, group) in layer.assets.chunks(n).enumerate() {
        if benches {
            ui.label(theme::secondary(format!("Test bench {}", index + 1)));
        }
        let mut nodes = vec![];
        ui.columns(n, |cells| {
            for (cell, &id) in cells.iter_mut().zip(group) {
                let Some(m) = sim.machines.iter().find(|m| m.id == id) else { continue };
                let (level, label) = status(m, facts);
                let active = *selected == Some(id);
                let frame = egui::Frame::new()
                    .corner_radius(9)
                    .fill(if active { Color32::from_rgb(232, 240, 255) } else { theme::SURFACE })
                    .stroke(Stroke::new(1., if active { theme::ACCENT } else { theme::LINE }))
                    .inner_margin(6)
                    .show(cell, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 2.;
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 63.), egui::Sense::hover());
                            draw(&ui.painter_at(r), r.center(), id, level.color());
                            ui.label(RichText::new(name(id)).size(15.).family(theme::medium()));
                            ui.label(theme::secondary(id).size(13.));
                            ui.label(RichText::new(label).size(14.).color(level.color()).family(theme::medium()));
                        });
                    });
                let rect = frame.response.rect;
                nodes.push(rect);
                let hit = cell
                    .interact(rect, cell.scope_id().with(id), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!("{} · Show readings", m.name));
                if hit.hovered() {
                    cell.painter().rect_stroke(rect, 9, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                }
                if hit.clicked() {
                    *selected = if active { None } else { Some(id) };
                }
            }
        });
        for pair in nodes.windows(2) {
            let y = pair[0].top() + 38.;
            ui.painter()
                .line_segment([egui::pos2(pair[0].right(), y), egui::pos2(pair[1].left(), y)], Stroke::new(2., theme::SECONDARY));
        }
    }
}

fn draw(p: &egui::Painter, center: Pos2, id: &str, signal: Color32) {
    let ink = Color32::from_rgb(44, 67, 101);
    let steel = Color32::from_rgb(191, 208, 229);
    let pale = Color32::from_rgb(232, 240, 251);
    let blue = theme::ACCENT;
    let copper = Color32::from_rgb(205, 134, 62);
    let at = |x: f32, y: f32| center + vec2(x, y);
    let block = |x, y, w, h, c| {
        let r = Rect::from_center_size(at(x, y), vec2(w, h));
        p.rect_filled(r, 2, c);
        p.rect_stroke(r, 2, Stroke::new(1.2, ink), egui::StrokeKind::Inside);
    };
    let line = |x, y, u, v, c| {
        p.line_segment([at(x, y), at(u, v)], Stroke::new(1.6, c));
    };
    let disk = |x, y, r, c| {
        p.circle_filled(at(x, y), r, c);
        p.circle_stroke(at(x, y), r, Stroke::new(1.2, ink));
    };
    let base = || {
        block(0., 21., 66., 9., steel);
        disk(24., 21., 2.5, signal);
    };
    match id.split('-').next().unwrap_or_default() {
        "CLN" => {
            block(0., 0., 64., 48., pale);
            block(0., -20., 68., 9., steel);
            for x in [-20., 0., 20.] {
                line(x, -12., x, 1., blue);
                line(x - 3., -3., x, 1., blue);
                line(x + 3., -3., x, 1., blue);
            }
            block(0., 12., 30., 8., steel);
            base();
        }
        "EBL" | "FCB" => {
            block(-24., 0., 8., 48., steel);
            block(-4., -21., 48., 8., steel);
            block(0., -10., 22., 16., pale);
            block(0., 0., 12., 6., ink);
            if id.starts_with("EBL") {
                line(0., 3., 0., 12., blue);
                block(0., 14., 38., 4., copper);
            } else {
                block(0., 6., 21., 5., blue);
                block(0., 14., 34., 5., copper);
                for x in [-7., 0., 7.] {
                    disk(x, 10., 1.5, copper);
                }
            }
            base();
        }
        "SPT" | "EVP" | "ICP" => {
            block(0., 0., 52., 44., pale);
            block(0., -21., 62., 7., steel);
            block(0., -13., 34., 5., if id.starts_with("SPT") { copper } else { ink });
            block(0., 12., 36., 5., copper);
            for i in -2..=2 {
                let x = i as f32 * 6.;
                if id.starts_with("ICP") {
                    line(x, -7., x + 3., 0., blue);
                    line(x + 3., 0., x, 7., blue);
                } else if id.starts_with("EVP") {
                    line(0., 8., x, -8., copper);
                } else {
                    disk(x, -6., 1.4, blue);
                    disk(x * 0.8, 2., 1.4, blue);
                }
            }
            base();
        }
        "WB" => {
            block(-20.,-6.,11.,44.,steel);
            disk(-19.,-17.,10.,copper);
            disk(-19.,-17.,4.,pale);
            line(-10.,-19.,12.,-19.,copper);
            block(12.,-10.,10.,20.,steel);
            line(12.,0.,12.,9.,copper);
            line(12.,9.,0.,3.,copper);
            line(0.,3.,-7.,9.,copper);
            block(4.,13.,33.,6.,blue);base();
        }
        "VNA" => {
            block(0.,0.,68.,46.,steel);
            block(-7.,-3.,42.,27.,ink);
            for i in -18..18 {
                let f=|i:i32|-10.+17./(1.+(i as f32/3.).powi(2));
                line(i as f32-7.,f(i),i as f32-6.,f(i+1),pale);
            }
            disk(24.,-9.,5.,signal);disk(24.,6.,4.,ink);
            for x in [-21.,-9.,3.]{disk(x,17.,3.,copper);}
        }
        "DCR" => {
            block(-19., -6., 16., 38., steel);
            block(-4., -17., 42., 12., pale);
            disk(7., -5., 16., steel);
            disk(7., -5., 11., pale);
            disk(7., -5., 4., blue);
            block(0., 14., 48., 4., copper);
            base();
        }
        "CMP" => {
            block(0., 0., 64., 46., steel);
            disk(-10., 0., 16., pale);
            for i in 0..6 {
                let a = i as f32 * std::f32::consts::TAU / 6.;
                line(-10., 0., -10. + a.cos() * 13., a.sin() * 13., ink);
            }
            disk(-10., 0., 4., blue);
            disk(19., -12., 4., signal);
            for y in [1., 6., 11.] {
                line(12., y, 25., y, ink);
            }
        }
        "DR" => {
            block(0., -23., 62., 7., steel);
            for x in [-17., 17.] {
                line(x, -19., x, 18., ink);
            }
            for (y, w) in [(-13., 50.), (-3., 46.), (7., 42.), (17., 38.)] {
                block(0., y, w, 5., copper);
            }
            block(0., 24., 14., 7., blue);
        }
        "CTL" => {
            for y in [-17., 0., 17.] {
                block(0., y, 61., 15., steel);
                block(-12., y, 26., 9., ink);
                for x in [11., 21.] {
                    disk(x, y, 3., if x == 11. { signal } else { pale });
                }
            }
        }
        "AMP" => {
            line(-35., 0., 35., 0., ink);
            block(0., 0., 50., 38., pale);
            p.add(egui::Shape::convex_polygon(vec![at(-12., -13.), at(14., 0.), at(-12., 13.)], blue, Stroke::new(1., ink)));
            for x in [-29., 29.] {
                block(x, 0., 7., 14., copper);
            }
        }
        _ => {
            for d in [-15., -5., 5., 15.] {
                line(d, -26., d, 26., copper);
                line(-26., d, 26., d, copper);
            }
            block(0., 0., 43., 43., ink);
            block(0., 0., 34., 34., blue);
            for x in -1..=1 {
                for y in -1..=1 {
                    disk(x as f32 * 10., y as f32 * 10., 3., pale);
                }
            }
        }
    }
}

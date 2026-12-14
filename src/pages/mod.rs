mod machine_map;
pub mod equipment;
pub mod layers;
pub mod overview;
pub mod production;
pub mod simulation;
pub mod testing;

use eframe::egui::{self, RichText, Ui};

/// AI model picker shared by the sidebar and the Scenarios page.
pub fn model_picker(ui: &mut Ui, id: &str, width: f32) {
    let current = crate::llm::model();
    egui::ComboBox::from_id_salt(("model", id))
        .selected_text(RichText::new(crate::llm::model_name(&current)).family(crate::theme::medium()))
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (i, (model, name)) in crate::llm::MODELS.iter().enumerate() {
                let label = if i == 0 { format!("{name} · default") } else { name.to_string() };
                if ui.selectable_label(current == *model, label).on_hover_text(*model).clicked() {
                    crate::llm::set_model(model);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ai, replay, scenarios, sim, theme};
    use eframe::egui;

    #[test]
    fn page_content_fits_available_width() {
        let sim = sim::Sim::new();
        let mut state = simulation::State::default();
        let case = scenarios::Scenario::Cooling;
        let mut playback = replay::Replay::new(case.setup(), case.data());
        playback.run_to_end();
        use crate::forecast::{Forecast, ForecastState, Prediction, Risk};
        for (row, risk) in [(29, Risk::Normal), (59, Risk::Likely)] {
            playback.forecast.items.push(Forecast {
                row,
                x: row as f64,
                state: ForecastState::Done(Prediction {
                    risk,
                    pattern: "CMP-02 cooling water is warming with a +4.2 noise SD trend; DR-02 has not yet followed.".into(),
                    prediction: "CMP-02 is forecast to leave its normal range in about 149 s; the mixing chamber may follow toward 15 mK.".into(),
                    eta: Some(149.),
                    model: "openai/gpt-6-luna".into(),
                }),
            });
        }
        state.replay = Some(playback);
        let mut overflow = vec![];
        for expanded in [true, false] {
            for width in [420., 504., 805., 860., 930., 1280.] {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                ctx.memory_mut(|m| m.set_everything_is_visible(expanded));
                for page in ["Layers", "Production", "Testing", "Equipment", "Alerts", "Scenarios"] {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 2000.))),
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| {
                        ui.set_width(width);
                        match page {
                            "Layers" => layers::show(ui, &sim, &mut Default::default()),
                            "Production" => production::show(ui, &sim, &mut Default::default()),
                            "Testing" => testing::show(ui, &sim, &mut Default::default()),
                            "Equipment" => equipment::show(ui, &sim, &mut Default::default()),
                            "Alerts" => {
                                overview::show(ui, &sim, &ai::Analyst::default(), &mut Default::default());
                            }
                            _ => {
                                simulation::show(ui, &mut state);
                            }
                        }
                        if ui.min_rect().width() > width + 1. {
                            overflow.push((page, width, ui.min_rect().width()));
                        }
                    });
                    output.textures_delta.clear();
                }
            }
        }
        assert!(overflow.is_empty(), "Overflow: {overflow:?}");
    }
}

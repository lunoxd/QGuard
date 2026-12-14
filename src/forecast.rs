//! Live AI forecasts during a scenario run.
//!
//! Alerts fire only once a reading has left its learned range. Forecasts run
//! before that: every few rows after the baseline, the AI is shown the readings
//! seen so far (never the rest of the file) with simple trend statistics, and asked
//! whether an unusual pattern is forming and when the limit would be reached.
//! Playback holds while a forecast is being written, so each forecast is shown at
//! the moment its data ends, as it would be with a real 1 Hz sensor.

use std::sync::mpsc::{self, Receiver};

use serde::Deserialize;

use crate::llm::{self, ChatMessage, LlmConfig};
use crate::replay::{Replay, Watch};

/// At most this many forecasts per run.
pub const MAX_FORECASTS: usize = 40;
/// Rows compared for the current trend.
const TREND_ROWS: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    Normal,
    Watch,
    Likely,
}

#[derive(Clone)]
pub struct Prediction {
    pub risk: Risk,
    pub pattern: String,
    pub prediction: String,
    /// Time from this forecast until the predicted limit or range exit, in x-axis units.
    pub eta: Option<f64>,
    pub model: String,
}

#[derive(Clone)]
pub enum ForecastState {
    Writing,
    Done(Prediction),
    Failed(String),
}

#[derive(Clone)]
pub struct Forecast {
    /// The last row the AI saw.
    pub row: usize,
    pub x: f64,
    pub state: ForecastState,
}

impl Forecast {
    pub fn done(&self) -> Option<&Prediction> {
        match &self.state {
            ForecastState::Done(p) => Some(p),
            _ => None,
        }
    }
}

pub struct Forecaster {
    /// Live forecasts on; off in tests so they never call the network.
    pub on: bool,
    pub items: Vec<Forecast>,
    pending: Option<Receiver<Result<Prediction, String>>>,
    failures: usize,
}

impl Default for Forecaster {
    fn default() -> Self {
        Self { on: !cfg!(test), items: Vec::new(), pending: None, failures: 0 }
    }
}

impl Forecaster {
    pub fn clear(&mut self) {
        self.items.clear();
        self.pending = None;
        self.failures = 0;
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn latest(&self) -> Option<&Forecast> {
        self.items.iter().rev().find(|f| f.done().is_some())
    }
    /// The first forecast that saw something unusual.
    pub fn first_flag(&self) -> Option<&Forecast> {
        self.items.iter().find(|f| f.done().is_some_and(|p| p.risk > Risk::Normal))
    }
}

impl Replay {
    /// Rows between forecasts: about 24 per run, never closer than 10 rows.
    pub fn forecast_step(&self) -> usize {
        (self.data.rows / 24).max(10)
    }

    /// Playback waits while the AI writes a forecast.
    pub fn forecast_holding(&self) -> bool {
        self.forecast.on && self.forecast.busy()
    }

    /// A forecast is due before playing row `self.cursor`.
    pub fn forecast_due(&self) -> bool {
        let f = &self.forecast;
        if !f.on || f.busy() || f.failures >= 2 || f.items.len() >= MAX_FORECASTS || self.watches.is_empty() {
            return false;
        }
        if self.cursor < self.baseline_rows() || self.finished() {
            return false;
        }
        let seen = self.cursor - 1;
        f.items.last().is_none_or(|last| seen >= last.row + self.forecast_step())
    }

    pub fn start_forecast(&mut self, ctx: &eframe::egui::Context) {
        let row = self.cursor - 1;
        let cfg = match LlmConfig::from_env() {
            Ok(c) => c,
            Err(e) => {
                self.forecast.failures += 1;
                self.forecast.items.push(Forecast { row, x: self.x[row], state: ForecastState::Failed(e) });
                return;
            }
        };
        let messages = self.forecast_prompt(row);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = llm::chat(&cfg, &messages, true).and_then(|t| parse(&t, &cfg.model));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.forecast.items.push(Forecast { row, x: self.x[row], state: ForecastState::Writing });
        self.forecast.pending = Some(rx);
    }

    pub fn poll_forecast(&mut self) {
        let Some(rx) = &self.forecast.pending else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.forecast.pending = None;
        let state = match result {
            Ok(p) => {
                self.forecast.failures = 0;
                ForecastState::Done(p)
            }
            Err(e) => {
                self.forecast.failures += 1;
                ForecastState::Failed(e)
            }
        };
        if let Some(last) = self.forecast.items.last_mut() {
            last.state = state;
        }
    }

    /// What the AI sees for a forecast: only rows up to and including `upto`.
    pub fn forecast_prompt(&self, upto: usize) -> Vec<ChatMessage> {
        use serde_json::json;
        let unit = &self.setup.x.label;
        let n = TREND_ROWS.min(upto + 1).max(2);
        let from = upto + 1 - n;
        let x_per_row = ((self.x[upto] - self.x[from]) / (n - 1) as f64).abs().max(1e-12);
        let limit = self.setup.failure.as_ref();
        let readings: Vec<_> = self
            .watches
            .iter()
            .map(|w| {
                let s = stats(self, w, upto);
                // Straight-line times only mean something when the trend stands out from the noise.
                let real_trend = (s.slope * (n - 1) as f64 / s.base_sd).abs() >= 3.;
                let toward_edge = if s.slope > 0. { w.hi - s.now } else { w.lo - s.now };
                let to_edge = (real_trend && s.slope != 0. && toward_edge / s.slope > 0. && s.now >= w.lo && s.now <= w.hi)
                    .then(|| format!("{:.0} {unit}", toward_edge / s.slope * x_per_row));
                let to_limit = limit.filter(|l| real_trend && l.column == w.spec.column).and_then(|l| {
                    let rows = (l.value - s.now) / s.slope;
                    (rows.is_finite() && rows > 0.).then(|| format!("{:.0} {unit}", rows * x_per_row))
                });
                // The same, allowing for a trend that is speeding up (last 15 rows vs the 15 before).
                let to_limit_accel = limit.filter(|l| real_trend && l.column == w.spec.column && upto >= 30).and_then(|l| {
                    let s2 = slope_between(self, w, upto - 14, upto);
                    let s1 = slope_between(self, w, upto - 29, upto - 15);
                    let a = (s2 - s1) / 15.;
                    let gap = l.value - s.now;
                    if a * s2 <= 0. || gap * s2 <= 0. {
                        return None;
                    }
                    // now + s2·t + a·t²/2 = limit, smallest positive t.
                    let disc = s2 * s2 + 2. * a * gap;
                    let t = (-s2 + disc.sqrt() * s2.signum()) / a;
                    (disc >= 0. && t.is_finite() && t > 0.).then(|| format!("{:.0} {unit}", t * x_per_row))
                });
                let recent: Vec<String> =
                    (upto.saturating_sub(48)..=upto).rev().step_by(4).map(|r| w.fmt(w.value(&self.data, r))).collect();
                json!({
                    "reading": w.spec.label,
                    "now": w.fmt(s.now),
                    "baseline_mean": w.fmt(s.base_mean),
                    "baseline_noise_sd": w.fmt(s.base_sd),
                    "learned_normal_range": format!("{} to {}", w.fmt(w.lo), w.fmt(w.hi)),
                    "mean_of_last_10": w.fmt(s.recent_mean),
                    "shift_from_baseline_in_noise_sd": format!("{:+.1}", (s.recent_mean - s.base_mean) / s.base_sd),
                    "fitted_trend_over_last_30_rows": w.fmt(s.slope * (n - 1) as f64),
                    "trend_in_noise_sd": format!("{:+.1}", s.slope * (n - 1) as f64 / s.base_sd),
                    "time_to_leave_normal_range_at_this_trend": to_edge,
                    "time_to_process_limit_at_this_trend": to_limit,
                    "time_to_process_limit_if_it_keeps_speeding_up": to_limit_accel,
                    "last_48_rows_every_4th_newest_last": recent.into_iter().rev().collect::<Vec<_>>(),
                })
            })
            .collect();
        let earlier: Vec<_> = self
            .forecast
            .items
            .iter()
            .filter_map(|f| f.done().map(|p| format!("{:.0} {unit}: {:?} · {}", f.x, p.risk, p.prediction)))
            .rev()
            .take(3)
            .collect();
        let alerts: Vec<_> = self.alerts.iter().filter(|a| a.row <= upto).map(|a| a.trigger.clone()).collect();
        let snapshot = json!({
            "dataset": self.setup.title,
            "component": self.setup.component,
            "about": self.setup.about,
            "source": self.setup.source.describe(),
            "now": format!("{:.1} {unit} (row {} of {})", self.x[upto], upto + 1, self.data.rows),
            "process_limit": limit.map(|l| format!("{} {} {}", l.column, l.op.symbol(), l.value)),
            "readings": readings,
            "rule_alerts_so_far": alerts,
            "your_previous_forecasts_newest_first": earlier,
        });
        let system = format!(
            r#"You are QuantumGuard's predictive monitor. A recording is being played back as if live; you only see the readings up to "now".
Your job is to spot an unusual pattern EARLY, before any reading leaves its normal range or reaches the process limit, and forecast what will happen. Rule-based alerts already handle readings that are out of range; you must be earlier than them.
Signs of a developing fault: a steady trend larger than the noise ("trend_in_noise_sd" beyond about ±3 and in the same direction as the recent samples), a mean shift ("shift_from_baseline_in_noise_sd" beyond about ±3), a trend that is speeding up, or one reading moving while a related reading starts to follow. Use "about" for how the readings are related.
Random noise inside the range is normal: then say so and do not cry wolf. A trend under 3 noise SD on its own is noise, never "likely"; time estimates are null when the trend is noise.
"eta" is the time until the process limit when one is set and you can estimate it, otherwise until the drifting reading leaves its normal range. Say which in "prediction".
Use only the numbers given. Never invent readings. Times are in {unit}. If "time_to_process_limit_at_this_trend" or "time_to_leave_normal_range_at_this_trend" is given, use it as a fact; say if the pattern is speeding up, which makes it sooner. When "time_to_process_limit_if_it_keeps_speeding_up" is given and recent samples show the rise speeding up, prefer it for "eta". When a leading reading drifts and the limit reading has not moved yet, you may forecast that it will follow, and say it is a forecast.
risk: "normal" (no unusual pattern), "watch" (unusual pattern forming, still in range), "likely" (on course to reach the limit or leave the range).
Reply with one JSON object:
{{"risk": "normal" | "watch" | "likely", "pattern": "one short sentence on what you see in the readings", "prediction": "one short sentence: what happens next and roughly when", "eta": number of {unit} from now until the limit or range exit, or null}}"#
        );
        vec![ChatMessage::system(system), ChatMessage::user(serde_json::to_string_pretty(&snapshot).unwrap())]
    }
}

struct Stats {
    now: f64,
    base_mean: f64,
    base_sd: f64,
    recent_mean: f64,
    /// Least-squares slope per row over the last TREND_ROWS rows.
    slope: f64,
}

fn stats(r: &Replay, w: &Watch, upto: usize) -> Stats {
    let vals = |a: usize, b: usize| -> Vec<(f64, f64)> {
        (a..=b).map(|i| (i as f64, w.value(&r.data, i))).filter(|(_, v)| v.is_finite()).collect()
    };
    let mean = |v: &[(f64, f64)]| v.iter().map(|p| p.1).sum::<f64>() / v.len().max(1) as f64;
    let base = vals(0, r.baseline_rows().min(upto + 1) - 1);
    let base_mean = mean(&base);
    let var = base.iter().map(|p| (p.1 - base_mean).powi(2)).sum::<f64>() / base.len().max(2) as f64;
    // Never zero, so ratios stay finite on flat signals.
    let base_sd = var.sqrt().max(base_mean.abs() * 1e-4).max(1e-9);
    let recent = vals(upto.saturating_sub(9), upto);
    let window = vals(upto + 1 - TREND_ROWS.min(upto + 1), upto);
    let (mx, my) = (window.iter().map(|p| p.0).sum::<f64>() / window.len().max(1) as f64, mean(&window));
    let sxx: f64 = window.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = window.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    Stats {
        now: w.value(&r.data, upto),
        base_mean,
        base_sd,
        recent_mean: mean(&recent),
        slope: if sxx > 0. { sxy / sxx } else { 0. },
    }
}

/// Least-squares slope per row between two rows, inclusive.
fn slope_between(r: &Replay, w: &Watch, a: usize, b: usize) -> f64 {
    let pts: Vec<(f64, f64)> = (a..=b).map(|i| (i as f64, w.value(&r.data, i))).filter(|p| p.1.is_finite()).collect();
    let n = pts.len().max(1) as f64;
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx > 0. { sxy / sxx } else { 0. }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Raw {
    risk: String,
    pattern: String,
    prediction: String,
    eta: Option<serde_json::Value>,
}

fn parse(text: &str, model: &str) -> Result<Prediction, String> {
    let body = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```");
    let raw: Raw = serde_json::from_str(body).map_err(|e| format!("the AI reply was not valid JSON ({e})"))?;
    let risk = match raw.risk.to_lowercase().as_str() {
        "likely" => Risk::Likely,
        "watch" => Risk::Watch,
        _ => Risk::Normal,
    };
    let eta = raw.eta.and_then(|v| match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().split_whitespace().next().and_then(|t| t.parse().ok()),
        _ => None,
    });
    Ok(Prediction {
        risk,
        pattern: raw.pattern,
        prediction: raw.prediction,
        eta: eta.filter(|e| e.is_finite() && *e > 0. && risk > Risk::Normal),
        model: model.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenarios::{ALL, Scenario};

    #[test]
    fn prompt_only_uses_rows_seen_so_far() {
        let case = Scenario::Cooling;
        let r = Replay::new(case.setup(), case.data());
        let messages = r.forecast_prompt(60);
        let body: serde_json::Value = serde_json::from_str(&messages[1].content).unwrap();
        let w = &r.watches[0];
        assert_eq!(body["readings"][0]["now"], w.fmt(w.value(&r.data, 60)));
        let recent = body["readings"][0]["last_48_rows_every_4th_newest_last"].as_array().unwrap();
        assert_eq!(recent.last().unwrap(), &serde_json::json!(w.fmt(w.value(&r.data, 60))));
        assert!(body["now"].as_str().unwrap().contains("row 61 of"));
    }

    /// The trend statistics alone show the fault before the rule-based alert fires.
    #[test]
    fn trend_is_visible_before_the_first_alert() {
        for case in ALL {
            let mut r = Replay::new(case.setup(), case.data());
            r.run_to_end();
            let lead = &r.watches[0];
            let at = |row: usize| {
                let s = stats(&r, lead, row);
                s.slope * (TREND_ROWS - 1) as f64 / s.base_sd
            };
            let calm = (r.baseline_rows()..40).map(at).fold(0f64, |m, z| m.max(z.abs()));
            assert!(calm < 3., "{case:?} baseline trend {calm:.1} sd");
            match r.alerts.first() {
                Some(first) => {
                    let z = at(first.row - 10).abs();
                    println!("{case:?}: trend {z:.1} sd ten rows before the alert at row {}", first.row);
                    assert!(z > 3., "{case:?}");
                }
                None => assert_eq!(case, Scenario::Healthy),
            }
        }
    }

    #[test]
    fn forecasts_are_scheduled_after_the_baseline() {
        let case = Scenario::Cooling;
        let mut r = Replay::new(case.setup(), case.data());
        r.forecast.on = true;
        let mut due = vec![];
        while !r.finished() {
            if r.forecast_due() {
                due.push(r.cursor - 1);
                // Stand in for a finished forecast.
                r.forecast.items.push(Forecast { row: r.cursor - 1, x: r.x[r.cursor - 1], state: ForecastState::Writing });
            }
            r.cursor += 1;
        }
        assert_eq!(due.first(), Some(&(r.baseline_rows() - 1)));
        assert!(due.windows(2).all(|w| w[1] - w[0] == r.forecast_step()));
    }

    /// Allowing for acceleration lands much nearer the real breach than a straight line.
    #[test]
    fn speeding_up_estimate_is_closer() {
        let case = Scenario::Cooling;
        let mut r = Replay::new(case.setup(), case.data());
        r.run_to_end();
        let breach = r.alerts.iter().find(|a| a.watch.is_none()).unwrap().row as f64;
        let body: serde_json::Value = serde_json::from_str(&r.forecast_prompt(129).remove(1).content).unwrap();
        let secs = |k: &str| body["readings"][1][k].as_str().map(|s| s.trim_end_matches(" s").parse::<f64>().unwrap());
        let (line, curve) = (secs("time_to_process_limit_at_this_trend").unwrap(), secs("time_to_process_limit_if_it_keeps_speeding_up").unwrap());
        let actual = breach - 129.;
        println!("actual {actual} · straight line {line} · speeding up {curve}");
        assert!((curve - actual).abs() < (line - actual).abs());
    }

    #[test]
    fn parses_eta_forms() {
        let p = parse(r#"{"risk":"watch","pattern":"p","prediction":"q","eta":"95 s"}"#, "m").unwrap();
        assert_eq!((p.risk, p.eta), (Risk::Watch, Some(95.)));
        let p = parse(r#"{"risk":"normal","pattern":"","prediction":"","eta":null}"#, "m").unwrap();
        assert_eq!((p.risk, p.eta), (Risk::Normal, None));
        let p = parse(r#"{"risk":"normal","pattern":"","prediction":"","eta":400}"#, "m").unwrap();
        assert_eq!(p.eta, None, "a normal forecast carries no countdown");
    }

    /// Real forecasts on the heat-rise scenario: `cargo test live_forecast -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_forecast() {
        let _ = dotenvy::dotenv();
        let cfg = LlmConfig::from_env().expect("Rapid Router settings");
        for case in [Scenario::Cooling, Scenario::Healthy] {
            let mut r = Replay::new(case.setup(), case.data());
            r.run_to_end();
            println!("\n{case:?} · alerts at {:?}", r.alerts.iter().map(|a| a.row).collect::<Vec<_>>());
            for row in [39, 49, 59, 69] {
                let reply = llm::chat(&cfg, &r.forecast_prompt(row), true).expect("forecast");
                let p = parse(&reply, &cfg.model).unwrap();
                println!("row {row}: {:?} eta {:?}\n  {}\n  {}", p.risk, p.eta, p.pattern, p.prediction);
            }
        }
    }
}

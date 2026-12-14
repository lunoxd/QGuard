//! Synthetic one-second samples for demonstrations and offline regression tests.
use crate::replay::{Column, Dataset, FailureRule, Op, Replay, Setup, Source, Transform, WatchSpec, XAxis};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scenario {
    Cooling,
    Saw,
    Bonding,
    Readout,
    Wire,
    Analyzer,
    Healthy,
}
use Scenario::*;
/// Four simulated minutes, one sample a second.
pub const ROWS: usize = 240;
const BASELINE: usize = 30;
/// When the fault starts developing, in seconds.
const ONSET: f64 = 45.;
/// Seconds for the leading reading to drift its full amount.
const RAMP: f64 = 170.;
/// The following reading lags the leading one by a dead time, then a first-order response.
const DEAD_TIME: usize = 25;
const TAU: f64 = 30.;
pub const ALL: [Scenario; 7] = [Cooling, Saw, Bonding, Readout, Wire, Analyzer, Healthy];

/// One sensor: name, unit, normal level, change at full fault, noise amplitude.
type Signal = (&'static str, &'static str, f64, f64, f64);

/// Deterministic white noise in -1..1, slightly bell-shaped, so every run is identical.
fn noise(seed: u64, t: usize) -> f64 {
    let mut sum = 0.;
    for k in 0..3u64 {
        let mut z = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (t as u64 * 3 + k).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        sum += (z >> 11) as f64 / (1u64 << 53) as f64 * 2. - 1.;
    }
    sum / 3.
}

impl Scenario {
    /// The leading reading first, then the one that reaches the process limit. The second
    /// reading's change is sized so its limit sits near 55 % of the full fault.
    fn signals(self) -> [Signal; 2] {
        match self {
            Wire => [("WB-01 tool vibration", "µm", 0.8, 0.45, 0.02), ("WB-01 bond pull strength", "mN", 45., -27., 0.3)],
            Analyzer => [("VNA-01 cable loss", "dB", 1.2, 0.6, 0.015), ("VNA-01 resonance shift", "MHz", 0.5, 2.7, 0.02)],
            Cooling | Healthy => [("CMP-02 cooling water", "°C", 20., 7., 0.08), ("DR-02 mixing chamber", "mK", 10., 9., 0.06)],
            Saw => [("DCR-01 coolant flow", "L/min", 1.6, -0.5, 0.015), ("DCR-01 spindle temperature", "°C", 29., 5.5, 0.12)],
            Bonding => [("FCB-01 alignment error", "µm", 0.6, 0.45, 0.02), ("FCB-01 bond force", "N", 100., -9., 0.3)],
            Readout => [("AMP-01 TWPA gain", "dB", 21., -5., 0.08), ("QPU-B1 readout error", "%", 1.4, 2.9, 0.07)],
        }
    }
    pub fn setup(self) -> Setup {
        let (title, component, about) = match self {
            Wire => (
                "Weak wire bonds",
                "Layer 3 · Assembly",
                "The bonder's capillary is wearing. Tool vibration creeps up first; about a minute later pull strength \
                 starts falling toward the 30 mN reject limit.",
            ),
            Analyzer => (
                "Signal tester drift",
                "Layer 5 · QPU tests",
                "A loose test cable. Cable loss rises first, then the measured resonance shift climbs toward 2 MHz \
                 and good chips start to look bad.",
            ),
            Cooling => (
                "Compressor heat rise",
                "Layer 4 · Cooling",
                "The compressor's cooling water is warming as a chiller fouls. The fridge's mixing chamber follows \
                 it up and would reach 15 mK, where qubit tests are no longer valid.",
            ),
            Saw => (
                "Dicing saw overheating",
                "Layer 3 · Assembly",
                "A coolant filter is clogging. Coolant flow drops first, then spindle temperature climbs toward 32 °C.",
            ),
            Bonding => (
                "Chip alignment drift",
                "Layer 3 · Assembly",
                "The flip-chip bonder's alignment slowly drifts, and bond force falls toward the 95 N minimum.",
            ),
            Readout => (
                "Amplifier gain loss",
                "Layer 5 · QPU tests",
                "The readout amplifier is losing gain. Readout error follows and climbs toward 3%.",
            ),
            Healthy => (
                "Stable test bench",
                "Layer 4 · Cooling",
                "Both readings carry normal sensor noise and stay in range. Expect no alerts.",
            ),
        };
        let (op, value) = match self {
            Wire => (Op::AtMost, 30.),
            Analyzer => (Op::AtLeast, 2.),
            Saw => (Op::AtLeast, 32.),
            Bonding => (Op::AtMost, 95.),
            Readout => (Op::AtLeast, 3.),
            _ => (Op::AtLeast, 15.),
        };
        let signals = self.signals();
        Setup {
            title: title.into(),
            component: component.into(),
            about: about.into(),
            expect: if self == Healthy { "No alerts" } else { "Early warning well before the process limit" }.into(),
            source: Source::Demo(self),
            max_rows: ROWS,
            skip_rows: 0,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: XAxis { column: None, label: "s".into(), scale: 1. },
            watch: signals
                .iter()
                .map(|&(name, unit, ..)| WatchSpec {
                    column: name.into(),
                    label: name.into(),
                    unit: unit.into(),
                    transform: Transform::Scale(1.),
                })
                .collect(),
            failure: Some(FailureRule {
                column: signals[1].0.into(),
                op,
                value,
                label: format!("Simulated limit reached ({})", signals[1].1),
                detail_columns: vec![],
            }),
            baseline_rows: BASELINE,
        }
    }
    /// The leading reading drifts slowly at first and then faster (wear, fouling, a failing
    /// pump); the second reading follows after a delay. Nothing is repaired during the run,
    /// so the process limit is reached near the end. Both carry sensor noise.
    pub fn data(self) -> Dataset {
        let lead: Vec<f64> = (0..ROWS)
            .map(|i| if self == Healthy { 0. } else { ((i as f64 - ONSET).max(0.) / RAMP).powf(1.6) })
            .collect();
        let mut follow = vec![0.; ROWS];
        for i in 1..ROWS {
            let input = lead[i.saturating_sub(DEAD_TIME)];
            follow[i] = follow[i - 1] + (input - follow[i - 1]) / TAU;
        }
        let columns = self
            .signals()
            .into_iter()
            .enumerate()
            .map(|(index, (name, _, base, delta, jitter))| {
                let drift = if index == 0 { &lead } else { &follow };
                let seed = self as u64 * 16 + index as u64 + 1;
                let values = (0..ROWS)
                    .map(|i| {
                        // A slow wander plus sample-to-sample noise, like a real sensor.
                        let wander = 0.35 * (i as f64 / 23. + seed as f64).sin();
                        base + delta * drift[i] + jitter * (0.65 * noise(seed, i) + wander)
                    })
                    .collect();
                Column { name: name.into(), values }
            })
            .collect();
        Dataset { columns, rows: ROWS }
    }
}

/// Only use the last ten observed samples, never the rest of the test file.
pub fn prediction(r: &Replay) -> Option<String> {
    if !matches!(r.setup.source, Source::Demo(_)) || r.cursor < 10 || r.alerts.iter().any(|a| a.watch.is_none()) {
        return None;
    }
    let rule = r.setup.failure.as_ref()?;
    let w = r.watches.iter().find(|w| w.spec.column == rule.column)?;
    let at = r.cursor - 1;
    let now = w.value(&r.data, at);
    let slope = (now - w.value(&r.data, at - 9)) / 9.;
    let seconds = (rule.value - now) / slope;
    if !(1.0..=45.).contains(&seconds) {
        return None;
    }
    Some(format!("Prediction · {} may reach {} in about {:.0} simulated seconds", w.spec.label, w.fmt(rule.value), seconds))
}

/// Shared by the on-screen test result and the source regression tests: the leading
/// reading alerts first, the following one next, and both well before the process limit.
pub fn passed(r: &Replay) -> bool {
    if !r.finished() {
        return false;
    }
    match r.setup.source {
        Source::Demo(Healthy) => r.alerts.is_empty(),
        Source::Demo(_) => matches!(r.alerts.as_slice(), [first, second, limit] if first.watch == Some(0)
            && second.watch == Some(1) && limit.watch.is_none() && first.row >= r.baseline_rows()
            && first.row + 30 < limit.row),
        _ => false,
    }
}

pub fn summary(r: &Replay) -> String {
    let first = r.alerts.iter().find(|a| a.watch.is_some());
    let breach = r.alerts.iter().find(|a| a.watch.is_none());
    let state = if r.cursor < r.baseline_rows() {
        "Learning baseline"
    } else if first.is_none() && breach.is_none() {
        "No anomalies detected"
    } else if r.recovered() {
        "Back in range"
    } else if breach.is_some() {
        "Process limit reached"
    } else {
        "Early warning · limit not reached yet"
    };
    let ai = r.forecast.first_flag();
    match (ai, first, breach) {
        (Some(f), _, Some(b)) if f.row < b.row => format!("{state} · AI predicted it {:.0} s before the limit", b.x - f.x),
        (_, Some(a), Some(b)) if a.row < b.row => format!("{state} · Warned {:.0} s before the limit", b.x - a.x),
        _ => state.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_well_before_the_limit() {
        for case in ALL {
            let mut r = Replay::new(case.setup(), case.data());
            r.run_to_end();
            let rows: Vec<_> = r.alerts.iter().map(|a| a.row).collect();
            println!("{case:?} alerts at {rows:?}");
            assert!(passed(&r), "{case:?} {rows:?}");
            if case == Healthy {
                continue;
            }
            // At least a minute of warning before the limit.
            assert!(rows[0] + 60 <= rows[2], "{case:?} {rows:?}");
            assert!(summary(&r).starts_with("Process limit reached · Warned"));
            r.reset();
            assert!(r.alerts.is_empty());
            r.run_to_end();
            assert_eq!(rows, r.alerts.iter().map(|a| a.row).collect::<Vec<_>>());
        }
    }

    #[test]
    fn readings_are_noisy_and_never_fall_back() {
        for case in ALL {
            let data = case.data();
            for (i, c) in data.columns.iter().enumerate() {
                let steps = c.values.windows(2).filter(|w| w[0] != w[1]).count();
                assert!(steps > ROWS - 5, "{case:?} column {i} should change every sample");
                if case != Healthy {
                    // The fault keeps developing: the last 20 s are further from normal than any earlier 20 s.
                    let mean = |s: &[f64]| s.iter().sum::<f64>() / s.len() as f64;
                    let base = mean(&c.values[..BASELINE]);
                    let end = (mean(&c.values[ROWS - 20..]) - base).abs();
                    assert!(c.values.chunks(20).all(|s| (mean(s) - base).abs() <= end + 1e-9), "{case:?} {i}");
                }
            }
        }
    }
}

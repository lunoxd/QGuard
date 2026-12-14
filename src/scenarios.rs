//! Synthetic one-second samples for demonstrations and offline regression tests.
use crate::replay::{
    Column, Dataset, FailureRule, Op, Replay, Setup, Source, Transform, WatchSpec, XAxis,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scenario {
    Cooling,
    Bonding,
    Readout,
    Healthy,
}
use Scenario::*;
const ROWS: usize = 180;
pub const ALL: [Scenario; 4] = [Cooling, Bonding, Readout, Healthy];
impl Scenario {
    fn signals(self) -> [(&'static str, &'static str, f64, f64); 2] {
        match self {
            Cooling | Healthy => [
                ("CMP-02 cooling water", "°C", 20., 7.),
                ("DR-02 mixing chamber", "mK", 10., 7.),
            ],
            Bonding => [
                ("FCB-01 alignment error", "µm", 0.6, 1.2),
                ("FCB-01 bond force", "N", 100., -8.),
            ],
            Readout => [
                ("AMP-01 TWPA gain", "dB", 21., -5.),
                ("QPU-B1 readout error", "%", 1.4, 2.),
            ],
        }
    }
    pub fn setup(self) -> Setup {
        let (title, component, about) = match self {
            Cooling => (
                "Cooling water warms up",
                "Layer 4 · Cryogenics",
                "Compare compressor water temperature with the refrigerator’s 15 mK limit.",
            ),
            Bonding => (
                "Chip alignment drifts",
                "Layer 3 · Assembly",
                "Track alignment error and check whether bond force falls below 95 N.",
            ),
            Readout => (
                "Amplifier gain drops",
                "Layer 5 · QPU tests",
                "Watch amplifier gain and check whether readout error exceeds 3%.",
            ),
            Healthy => (
                "Stable test bench",
                "Layer 4 · Control run",
                "Both readings fluctuate within their normal ranges. Expect no alerts.",
            ),
        };
        let (op, value) = match self {
            Bonding => (Op::AtMost, 95.),
            Readout => (Op::AtLeast, 3.),
            _ => (Op::AtLeast, 15.),
        };
        let signals = self.signals();
        Setup {
            title: title.into(),
            component: component.into(),
            about: about.into(),
            expect: if self == Healthy {
                "No alerts"
            } else {
                "Early detection, limit breach and recovery"
            }
            .into(),
            source: Source::Demo(self),
            max_rows: ROWS,
            skip_rows: 0,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: XAxis {
                column: None,
                label: "s".into(),
                scale: 1.,
            },
            watch: signals
                .iter()
                .map(|&(name, unit, _, _)| WatchSpec {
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
                label: "Simulated process limit reached".into(),
                detail_columns: vec![],
            }),
            baseline_rows: 30,
        }
    }
    pub fn data(self) -> Dataset {
        let columns = self
            .signals()
            .into_iter()
            .enumerate()
            .map(|(index, (name, _, base, delta))| {
                let values = (0..ROWS)
                    .map(|i| {
                        let t = i as f64;
                        let rise = (t - 40. - 32. * index as f64) / 40.;
                        let fall = (148. - t) / 25.;
                        let drift = if self == Healthy {
                            0.
                        } else {
                            rise.min(fall).clamp(0., 1.)
                        };
                        base * (1. + 0.005 * (t * 0.7).sin()) + delta * drift
                    })
                    .collect();
                Column {
                    name: name.into(),
                    values,
                }
            })
            .collect();
        Dataset {
            columns,
            rows: ROWS,
        }
    }
}

pub fn summary(r: &Replay) -> String {
    let first = r.alerts.iter().find(|a| a.watch.is_some());
    let breach = r.alerts.iter().find(|a| a.watch.is_none());
    let recovered = r.cursor >= 9
        && r.watches.iter().all(|w| {
            (r.cursor - 9..r.cursor).all(|i| (w.lo..=w.hi).contains(&w.value(&r.data, i)))
        });
    let state = if r.cursor < r.baseline_rows() {
        "Learning baseline"
    } else if first.is_none() && breach.is_none() {
        "No anomalies detected"
    } else if recovered {
        "Back in range"
    } else if breach.is_some() {
        "Process limit reached"
    } else {
        "Unusual readings"
    };
    match (first, breach) {
        (Some(a), Some(b)) if a.row < b.row => format!(
            "{state} · First alert {:.0} s before the process limit",
            b.x - a.x
        ),
        _ => state.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_before_breach_and_recover() {
        for case in ALL {
            let mut r = Replay::new(case.setup(), case.data());
            r.run_to_end();
            if case == Healthy {
                assert!(r.alerts.is_empty());
                continue;
            }
            let rows: Vec<_> = r.alerts.iter().map(|a| a.row).collect();
            assert_eq!(rows.len(), 3, "{case:?} {rows:?}");
            assert_eq!(r.alerts[0].watch, Some(0));
            assert_eq!(r.alerts[1].watch, Some(1));
            assert!(r.alerts[2].watch.is_none());
            assert!(rows[0] >= 40 && rows[0] + 30 < rows[2]);
            assert!(summary(&r).starts_with("Back in range"));
            r.reset();
            assert!(r.alerts.is_empty());
            r.run_to_end();
            assert_eq!(rows, r.alerts.iter().map(|a| a.row).collect::<Vec<_>>());
        }
    }
}

//! Rule-based detection of current problems. These findings are the facts the
//! AI is given; it groups and explains them but must not invent others.

use crate::sim::{Component, MachineState, Sim, Stock, Verdict};
use crate::theme::Level;

/// A trend is reported early when it will leave its range within this many minutes.
pub const WATCH_MINUTES: f64 = 30.0;

#[derive(Clone, Debug)]
pub struct Finding {
    /// Stable key, used to notice when the set of problems changes.
    pub key: String,
    pub level: Level,
    /// Early warning (still in range) rather than a problem now.
    pub watch: bool,
    pub component: Option<Component>,
    pub equipment: String,
    pub text: String,
    /// "MACHINE/Metric label" when the finding is about one reading.
    pub metric_ref: Option<String>,
}

pub fn detect(sim: &Sim) -> Vec<Finding> {
    let mut out = Vec::new();

    for m in &sim.machines {
        if m.state() == MachineState::Maintenance {
            out.push(Finding {
                key: format!("maint:{}", m.id),
                level: Level::Neutral,
                watch: false,
                component: Some(m.component),
                equipment: m.id.into(),
                text: format!("{} ({}) is in planned maintenance and unavailable.", m.id, m.name),
                metric_ref: None,
            });
            continue;
        }
        for x in &m.metrics {
            let r = format!("{}/{}", m.id, x.label);
            let slope = x.slope_per_min(180);
            let trend = if slope.abs() * 60.0 >= 0.25 * (x.hi - x.lo) {
                format!(", {} {} per minute", if slope > 0.0 { "rising" } else { "falling" }, x.fmt(slope.abs()))
            } else {
                ", steady".into()
            };
            let level = x.level();
            if level != Level::Good {
                let side = if x.value > x.hi {
                    format!("above the normal maximum of {}", x.fmt(x.hi))
                } else {
                    format!("below the normal minimum of {}", x.fmt(x.lo))
                };
                out.push(Finding {
                    key: format!("metric:{r}"),
                    level,
                    watch: false,
                    component: Some(m.component),
                    equipment: m.id.into(),
                    text: format!("{} {} ({}) is {}, {side}{trend}.", m.id, x.label, m.name, x.fmt(x.value)),
                    metric_ref: Some(r),
                });
            } else if let Some(eta) = x.minutes_to_limit().filter(|e| *e <= WATCH_MINUTES) {
                out.push(Finding {
                    key: format!("watch:{r}"),
                    level: Level::Warning,
                    watch: true,
                    component: Some(m.component),
                    equipment: m.id.into(),
                    text: format!(
                        "{} {} ({}) is {}, still in range ({} to {}){trend}; at this rate it leaves the range in about {:.0} min.",
                        m.id, x.label, m.name, x.fmt(x.value), x.fmt(x.lo), x.fmt(x.hi), eta.max(1.0)
                    ),
                    metric_ref: Some(r),
                });
            } else {
                // Running close to a limit without a clear trend.
                let margin = 0.1 * (x.hi - x.lo);
                if (x.lo > 0.0 && x.value - x.lo < margin) || x.hi - x.value < margin {
                    out.push(Finding {
                        key: format!("near:{r}"),
                        level: Level::Warning,
                        watch: true,
                        component: Some(m.component),
                        equipment: m.id.into(),
                        text: format!(
                            "{} {} ({}) is {}, inside but within 10 % of its limit ({} to {}).",
                            m.id, x.label, m.name, x.fmt(x.value), x.fmt(x.lo), x.fmt(x.hi)
                        ),
                        metric_ref: Some(r),
                    });
                }
            }
        }
    }

    for mat in &sim.materials {
        let stock = mat.stock();
        if stock == Stock::Available {
            continue;
        }
        let delivery = mat.next_delivery.map(|d| format!(" Next delivery {d}.")).unwrap_or_else(|| " No delivery booked.".into());
        out.push(Finding {
            key: format!("material:{}", mat.name),
            level: stock.level(),
            watch: stock == Stock::Low,
            component: None,
            equipment: "Stores".into(),
            text: format!(
                "Material {} ({}): {} {} on hand, plan needs {} {}, status {}.{delivery}",
                mat.name, mat.spec, mat.on_hand, mat.unit, mat.needed, mat.unit, stock.label().to_lowercase()
            ),
            metric_ref: None,
        });
    }

    for c in &sim.coverage {
        let on_site: Vec<_> = sim.staff.iter().filter(|s| s.area == c.area && s.attendance.on_site()).collect();
        if on_site.len() >= c.required {
            continue;
        }
        let away: Vec<_> = sim
            .staff
            .iter()
            .filter(|s| s.area == c.area && !s.attendance.on_site())
            .map(|s| format!("{} ({}, {})", s.name, s.role, s.attendance.label().to_lowercase()))
            .collect();
        out.push(Finding {
            key: format!("staff:{}", c.area),
            level: if on_site.is_empty() { Level::Critical } else { Level::Warning },
            watch: false,
            component: None,
            equipment: c.area.into(),
            text: format!(
                "{} area has {} of {} required staff on site. Away: {}.",
                c.area,
                on_site.len(),
                c.required,
                away.join(", ")
            ),
            metric_ref: None,
        });
    }

    for q in sim.qpus.iter().filter(|q| q.verdict == Verdict::Fail) {
        let failed: Vec<_> = q
            .checks()
            .into_iter()
            .filter(|c| q.done(c.stage) && !c.pass)
            .map(|c| format!("{} {} (limit {})", c.label, c.value, c.limit))
            .collect();
        out.push(Finding {
            key: format!("qpu:{}", q.serial),
            level: Level::Serious,
            watch: false,
            component: Some(Component::Qpu),
            equipment: q.serial.clone(),
            text: format!("{} failed test in {}: {}.", q.serial, q.fridge, failed.join("; ")),
            metric_ref: None,
        });
    }

    out.sort_by(|a, b| a.watch.cmp(&b.watch).then(b.level.cmp(&a.level)));
    out
}

/// A fingerprint of which problems exist (not their exact values).
pub fn problem_set(findings: &[Finding]) -> Vec<String> {
    let mut keys: Vec<_> = findings
        .iter()
        .filter(|f| f.level != Level::Neutral)
        .map(|f| format!("{}:{:?}", f.key, f.level))
        .collect();
    keys.sort();
    keys
}

//! "Ask" assistant: answers questions about what is happening right now.
//!
//! Every question is sent with a fresh snapshot of the plant (readings, problems,
//! materials, people, tests, the latest check and any running replay), so the
//! answer reflects the moment it was asked. All calls go through Rapid Router.

use std::sync::mpsc::{self, Receiver};

use serde_json::json;

use crate::ai::Analysis;
use crate::findings;
use crate::knowledge::FAILURE_MODES;
use crate::llm::{self, ChatMessage, LlmConfig};
use crate::replay::{AiState, Replay};
use crate::sim::{MachineState, Sim, Stock, Verdict};
use crate::theme::Level;

pub struct Turn {
    pub from_user: bool,
    pub text: String,
}

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    pub turns: Vec<Turn>,
    pub input: String,
    pending: Option<Receiver<Result<String, String>>>,
}

pub const STARTERS: [&str; 4] = [
    "What needs attention right now?",
    "Why is bench 2 having problems?",
    "What is short in Layer 3 and which machines are at risk?",
    "Explain what T1 means and why it matters.",
];

impl Chat {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn ask(&mut self, question: String, snapshot: serde_json::Value, ctx: &eframe::egui::Context) {
        let question = question.trim().to_string();
        if question.is_empty() || self.busy() {
            return;
        }
        self.turns.push(Turn { from_user: true, text: question });
        let cfg = match LlmConfig::from_env() {
            Ok(c) => c,
            Err(e) => {
                self.turns.push(Turn { from_user: false, text: format!("I can't answer yet: {e}") });
                return;
            }
        };
        let mut messages = vec![ChatMessage::system(system_prompt(&snapshot))];
        // The last few exchanges, so follow-up questions make sense.
        let from = self.turns.len().saturating_sub(12);
        for t in &self.turns[from..] {
            messages.push(ChatMessage {
                role: if t.from_user { "user" } else { "assistant" }.into(),
                content: t.text.clone(),
            });
        }
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(llm::chat(&cfg, &messages, false));
            ctx.request_repaint();
        });
        self.pending = Some(rx);
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        if let Ok(result) = rx.try_recv() {
            let text = match result {
                Ok(t) => clean(&t),
                Err(e) => format!("Sorry, I couldn't get an answer: {e}"),
            };
            self.turns.push(Turn { from_user: false, text });
            self.pending = None;
        }
    }
}

/// Strip markdown the panel can't show (headings, bold markers).
fn clean(text: &str) -> String {
    text.lines()
        .map(|l| {
            let l = l.trim_start_matches('#').trim_start();
            let l = l.replace("**", "").replace("__", "");
            if let Some(rest) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                format!("• {rest}")
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn system_prompt(snapshot: &serde_json::Value) -> String {
    format!(
        r#"You are the assistant inside QuantumGuard, a monitoring app for a superconducting quantum processor (QPU) production line.
People on the shift ask you what is going on and what it means.

Rules:
- Answer from the live snapshot below. It is the truth right now; it was taken the moment the question was asked.
- Never invent readings, people, times or events. If something is not in the snapshot, say you can't see it.
- Be short and plain: 2–6 sentences, or a few bullets starting with "• ". No markdown headings or bold.
- Lead with the answer. Give numbers with units. Name equipment by plain name and ID, e.g. "bench 2 compressor (CMP-02)".
- When asked to explain a concept, explain it simply, then relate it to what the snapshot shows.
- When asked what to do, give concrete steps and who on site should do them.
- All plant data on the main pages is simulated for this demo; replay data may be synthetic or recorded. Keep replay separate from current plant data. Say so only if asked where data comes from.

Failure modes for this hardware:
{FAILURE_MODES}

Live snapshot:
{}"#,
        serde_json::to_string_pretty(snapshot).unwrap_or_default()
    )
}

/// Everything QuantumGuard knows right now, in compact form.
pub fn snapshot(sim: &Sim, analysis: Option<&Analysis>, replay: Option<&Replay>) -> serde_json::Value {
    let now = chrono::Local::now().format("%A %d %B %Y, %H:%M:%S").to_string();
    let problems: Vec<_> = findings::detect(sim)
        .into_iter()
        .filter(|f| f.level != Level::Good)
        .map(|f| {
            json!({
                "severity": format!("{:?}", f.level).to_lowercase(),
                "early_warning": f.watch,
                "layer": crate::pages::layers::label(&f),
                "fact": f.text,
            })
        })
        .collect();
    let equipment: Vec<_> = sim
        .machines
        .iter()
        .map(|m| {
            let state = match m.state() {
                MachineState::Running => "ok",
                MachineState::Warning => "out of range",
                MachineState::Fault => "fault",
                MachineState::Maintenance => "planned maintenance",
            };
            json!({
                "id": m.id,
                "name": m.name,
                "where": m.group,
                "part": m.component.name(),
                "state": state,
                "readings": m.metrics.iter().map(|x| format!(
                    "{}: {} (normal {} to {}, trend {:+.*}/min)",
                    x.label, x.fmt(x.value), x.fmt(x.lo), x.fmt(x.hi), x.decimals + 1, x.slope_per_min(180)
                )).collect::<Vec<_>>(),
            })
        })
        .collect();
    let materials: Vec<_> = sim
        .materials
        .iter()
        .map(|m| {
            let s = match m.stock() {
                Stock::Out => "out",
                Stock::Short => "short for plan",
                Stock::Low => "low",
                Stock::Available => "ok",
            };
            format!(
                "{}: {} {u} on hand, plan needs {} {u}, {s}{}",
                m.name,
                m.on_hand,
                m.needed,
                m.next_delivery.map(|d| format!(", delivery {d}")).unwrap_or_default(),
                u = m.unit
            )
        })
        .collect();
    let people: Vec<_> = sim
        .staff
        .iter()
        .map(|s| format!("{}, {} ({}): {}{}", s.name, s.role, s.area, s.attendance.label(), s.check_in.map(|t| format!(" at {t}")).unwrap_or_default()))
        .collect();
    let tests: Vec<_> = sim
        .qpus
        .iter()
        .map(|q| {
            let failed: Vec<_> = q.checks().into_iter().filter(|c| q.done(c.stage) && !c.pass).map(|c| format!("{} {} (needs {})", c.label, c.value, c.limit)).collect();
            json!({
                "unit": q.serial,
                "fridge": q.fridge,
                "result": match q.verdict { Verdict::Pass => "passed", Verdict::Fail => "failed", Verdict::Testing => "testing" },
                "progress": format!("{:.0} %", q.progress() * 100.0),
                "failed_checks": failed,
            })
        })
        .collect();
    let latest_check = analysis.map(|a| {
        json!({
            "checked_at": a.made_at,
            "cards": a.cards.iter().map(|c| json!({
                "title": c.title, "severity": format!("{:?}", c.level), "why": c.explanation, "steps": c.actions, "owner": c.owner,
            })).collect::<Vec<_>>(),
        })
    });
    let replay = replay.map(|r| {
        json!({
            "dataset": r.setup.title,
            "source": if matches!(r.setup.source, crate::replay::Source::Demo(_)) {"Synthetic training scenario"}else{"Imported dataset"},
            "simulation_result": matches!(r.setup.source, crate::replay::Source::Demo(_)).then(||crate::scenarios::summary(r)),
            "readings": r.watches.iter().filter_map(|w|r.cursor.checked_sub(1).map(|i|format!("{} {} (learned {} to {})",w.spec.label,w.fmt(w.value(&r.data,i)),w.fmt(w.lo),w.fmt(w.hi)))).collect::<Vec<_>>(),
            "about": r.setup.about,
            "position": format!("row {} of {}", r.cursor, r.data.rows),
            "playing": r.playing,
            "ai_forecasts_made_before_alerts": r.forecast.items.iter().filter_map(|f| f.done().map(|p|
                format!("{:.1} {}: {:?} · {} · {}", f.x, r.setup.x.label, p.risk, p.pattern, p.prediction))).collect::<Vec<_>>(),
            "alerts": r.alerts.iter().map(|a| match &a.ai {
                AiState::Done { title, summary, .. } => format!("row {}: {title}. {summary}", a.row + 1),
                _ => format!("row {}: {}", a.row + 1, a.trigger),
            }).collect::<Vec<_>>(),
        })
    });
    json!({
        "time_now": now,
        "layers": crate::pages::layers::LAYERS.iter().enumerate().map(|(i,l)| json!({
            "layer": i + 1, "name": l.name, "machines": l.assets, "materials": l.inputs,
            "recent_returns_to_range": crate::pages::layers::recent(sim,l).into_iter().take(5).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "production_today": {
            "passed": sim.production.passed,
            "failed": sim.production.failed,
            "target": sim.production.target,
            "stages": sim.production.stages.iter().map(|s| format!("{}: {}", s.name, s.count)).collect::<Vec<_>>(),
        },
        "problems_now": problems,
        "latest_ai_check": latest_check,
        "equipment": equipment,
        "materials": materials,
        "people": people,
        "qpu_tests": tests,
        "replay": replay,
    })
}

#[cfg(test)]
mod live {
    use super::*;

    /// `cargo test live_chat -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_chat() {
        let _ = dotenvy::dotenv();
        let cfg = LlmConfig::from_env().expect(".env");
        let mut sim = Sim::new();
        for _ in 0..10 * 60 {
            sim.step();
        }
        let snap = snapshot(&sim, None, None);
        println!("snapshot {} chars", snap.to_string().len());
        for q in [STARTERS[0], STARTERS[1], "Is Farhan in today?", "What's the weather outside?"] {
            let t = std::time::Instant::now();
            let msgs = vec![ChatMessage::system(system_prompt(&snap)), ChatMessage::user(q)];
            let a = clean(&llm::chat(&cfg, &msgs, false).expect("chat"));
            println!("\nQ: {q}  ({:.1}s)\nA: {a}", t.elapsed().as_secs_f32());
        }
    }
}

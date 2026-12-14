//! AI analyst: turns the rule-based findings into the Overview's problem cards.
//!
//! The model (via Rapid Router) groups related findings, names the likely failure
//! mode from the knowledge base, and writes the explanation and next steps. It
//! decides which cards exist and which live readings each card charts. If the call
//! fails, the Overview falls back to one card per finding.

use std::sync::mpsc::{self, Receiver};

use serde::Deserialize;

use crate::findings::{self, Finding};
use crate::knowledge::FAILURE_MODES;
use crate::llm::{self, ChatMessage, LlmConfig};
use crate::sim::{Component, Sim, Verdict};
use crate::theme::Level;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Problem,
    Watch,
}

#[derive(Clone)]
pub struct Card {
    pub kind: CardKind,
    pub level: Level,
    pub title: String,
    pub component: String,
    pub equipment: Vec<String>,
    pub failure_mode: String,
    pub explanation: String,
    pub evidence: Vec<String>,
    pub impact: String,
    pub actions: Vec<String>,
    pub owner: String,
    /// "MACHINE/Metric label" references, checked to exist.
    pub metrics: Vec<String>,
}

#[derive(Clone)]
pub enum Source {
    Ai { model: String },
    Rules { reason: String },
}

#[derive(Clone)]
pub struct Analysis {
    pub headline: String,
    pub cards: Vec<Card>,
    pub made_at: String,
    pub source: Source,
    /// Fingerprint of the problems this analysis covered.
    pub problem_set: Vec<String>,
}

type Pending = (Receiver<Result<(String, Vec<Card>), String>>, Vec<String>, Vec<Finding>);

#[derive(Default)]
pub struct Analyst {
    pending: Option<Pending>,
    pub current: Option<Analysis>,
}

impl Analyst {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Start a new analysis in the background.
    pub fn start(&mut self, sim: &Sim, ctx: &eframe::egui::Context) {
        if self.busy() {
            return;
        }
        let found = findings::detect(sim);
        let set = findings::problem_set(&found);
        let (tx, rx) = mpsc::channel();

        match LlmConfig::from_env() {
            Ok(cfg) => {
                let messages = prompt(sim, &found);
                let valid_refs = all_refs(sim);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let result = llm::chat(&cfg, &messages, true)
                        .and_then(|text| parse(&text, &valid_refs));
                    let _ = tx.send(result);
                    ctx.request_repaint();
                });
            }
            Err(e) => {
                let _ = tx.send(Err(e));
            }
        }
        self.pending = Some((rx, set, found));
    }

    /// Collect a finished analysis, if any.
    pub fn poll(&mut self, model: &str) {
        let Some((rx, _, _)) = &self.pending else { return };
        let Ok(result) = rx.try_recv() else { return };
        let (_, set, found) = self.pending.take().unwrap();
        let made_at = chrono::Local::now().format("%H:%M").to_string();
        self.current = Some(match result {
            Ok((headline, cards)) => Analysis {
                headline,
                cards,
                made_at,
                source: Source::Ai { model: model.to_string() },
                problem_set: set,
            },
            Err(reason) => rules_only(&found, made_at, set, reason),
        });
    }
}

fn all_refs(sim: &Sim) -> Vec<String> {
    sim.machines
        .iter()
        .flat_map(|m| m.metrics.iter().map(move |x| format!("{}/{}", m.id, x.label)))
        .collect()
}

fn prompt(sim: &Sim, found: &[Finding]) -> Vec<ChatMessage> {
    use serde_json::json;

    let components = Component::STACK.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ");
    let stack: Vec<_> = sim
        .machines
        .iter()
        .filter(|m| m.component != Component::Fab)
        .map(|m| {
            json!({
                "id": m.id,
                "name": m.name,
                "component": m.component.name(),
                "bench": m.group,
                "readings": m.metrics.iter().map(|x| json!({
                    "ref": format!("{}/{}", m.id, x.label),
                    "value": x.fmt(x.value),
                    "normal_range": format!("{} to {}", x.fmt(x.lo), x.fmt(x.hi)),
                    "trend_per_min": format!("{:+.*}", x.decimals + 1, x.slope_per_min(180)),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let on_site: Vec<_> = sim
        .staff
        .iter()
        .filter(|s| s.attendance.on_site())
        .map(|s| format!("{} — {} ({})", s.name, s.role, s.area))
        .collect();
    let in_test: Vec<_> = sim
        .qpus
        .iter()
        .filter(|q| q.verdict == Verdict::Testing)
        .map(|q| format!("{} in {} ({:.0} % through the test sequence)", q.serial, q.fridge, q.progress() * 100.0))
        .collect();
    let snapshot = json!({
        "findings": found.iter().map(|f| json!({
            "kind": if f.level == Level::Neutral { "info" } else if f.watch { "early_warning" } else { "problem" },
            "severity": format!("{:?}", f.level).to_lowercase(),
            "component": f.component.map(|c| c.name()),
            "equipment": f.equipment,
            "fact": f.text,
            "ref": f.metric_ref,
        })).collect::<Vec<_>>(),
        "cryo_test_stack": stack,
        "qpus_in_test": in_test,
        "production": {
            "passed_today": sim.production.passed,
            "failed_today": sim.production.failed,
            "target_today": sim.production.target,
        },
        "staff_on_site": on_site,
    });

    let system = format!(
        r#"You are QGuard's plant analyst for a superconducting quantum processing unit (QPU) production line.
Each cryogenic test bench is a stack of five components: {components}.
Fab and back-end equipment, materials and staffing also affect production.

Turn the findings into the cards shown on the plant Overview.
Rules:
- Use only the facts in the snapshot. Never invent readings, numbers, people or events.
- Group findings that share a cause into ONE card and explain the chain, e.g. compressor cooling water warming → fridge mixing chamber warming → qubit T1 falling.
- Name the likely failure mode from the knowledge base only when the evidence fits it; otherwise write "Unclear from current data".
- "problem" cards: something out of range, failed or short now. "watch" cards: early warnings still in range. At most 6 problem cards and 3 watch cards, most urgent first.
- Ignore planned maintenance unless it affects another problem.
- Choose an owner role from staff who are on site; say if the usual role is away.
- "metrics" lists up to 3 reading refs to chart, copied exactly from the snapshot's "ref" values.
- Write plainly for a shift supervisor. Short sentences.

Knowledge base of failure modes:
{FAILURE_MODES}

Reply with one JSON object only:
{{
  "headline": "one sentence: the most important thing on the line right now",
  "cards": [{{
    "type": "problem" | "watch",
    "severity": "critical" | "serious" | "warning",
    "title": "short title, under 9 words",
    "component": "one of the five component names, or Materials, Staff, or Fab equipment",
    "equipment": ["IDs involved"],
    "failure_mode": "failure mode name from the knowledge base",
    "explanation": "2–3 sentences: what is happening and the likely cause",
    "evidence": ["facts with numbers, from the findings"],
    "impact": "one sentence on what this does to QPU output, test results or schedule",
    "actions": ["2–4 concrete next steps, in order"],
    "owner": "role (and name if on site)",
    "metrics": ["MACHINE/Reading label"]
  }}]
}}"#
    );

    vec![
        ChatMessage::system(system),
        ChatMessage::user(format!("Plant snapshot:\n{}", serde_json::to_string_pretty(&snapshot).unwrap())),
    ]
}

#[derive(Deserialize)]
struct RawAnalysis {
    #[serde(default)]
    headline: String,
    #[serde(default)]
    cards: Vec<RawCard>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawCard {
    #[serde(rename = "type")]
    kind: String,
    severity: String,
    title: String,
    component: String,
    equipment: Vec<String>,
    failure_mode: String,
    explanation: String,
    evidence: Vec<String>,
    impact: String,
    actions: Vec<String>,
    owner: String,
    metrics: Vec<String>,
}

fn parse(text: &str, valid_refs: &[String]) -> Result<(String, Vec<Card>), String> {
    // Tolerate a fenced reply even though JSON mode was requested.
    let body = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```");
    let raw: RawAnalysis =
        serde_json::from_str(body).map_err(|e| format!("the AI reply was not valid JSON ({e})"))?;
    let cards = raw
        .cards
        .into_iter()
        .filter(|c| !c.title.trim().is_empty())
        .map(|c| Card {
            kind: if c.kind.eq_ignore_ascii_case("watch") { CardKind::Watch } else { CardKind::Problem },
            level: match c.severity.to_lowercase().as_str() {
                "critical" => Level::Critical,
                "serious" => Level::Serious,
                _ => Level::Warning,
            },
            title: c.title,
            component: c.component,
            equipment: c.equipment,
            failure_mode: c.failure_mode,
            explanation: c.explanation,
            evidence: c.evidence,
            impact: c.impact,
            actions: c.actions,
            owner: c.owner,
            // Only chart readings that exist.
            metrics: c.metrics.into_iter().filter(|r| valid_refs.contains(r)).take(3).collect(),
        })
        .collect::<Vec<_>>();
    if cards.is_empty() && raw.headline.is_empty() {
        return Err("the AI reply had no cards".into());
    }
    Ok((raw.headline, cards))
}

/// Fallback when the AI is unavailable: one card per finding, no grouping.
fn rules_only(found: &[Finding], made_at: String, set: Vec<String>, reason: String) -> Analysis {
    let cards = found
        .iter()
        .filter(|f| f.level != Level::Neutral)
        .map(|f| Card {
            kind: if f.watch { CardKind::Watch } else { CardKind::Problem },
            level: f.level,
            title: f.equipment.clone(),
            component: f.component.map(|c| c.name().to_string()).unwrap_or_default(),
            equipment: vec![f.equipment.clone()],
            failure_mode: String::new(),
            explanation: f.text.clone(),
            evidence: Vec::new(),
            impact: String::new(),
            actions: Vec::new(),
            owner: String::new(),
            metrics: f.metric_ref.iter().cloned().collect(),
        })
        .collect::<Vec<_>>();
    let n = cards.iter().filter(|c| c.kind == CardKind::Problem).count();
    Analysis {
        headline: format!("{n} problems found by the built-in rules."),
        cards,
        made_at,
        source: Source::Rules { reason },
        problem_set: set,
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// Calls Rapid Router for real: `cargo test live_analysis -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_analysis() {
        let _ = dotenvy::dotenv();
        let cfg = LlmConfig::from_env().expect("Rapid Router settings in .env");
        let mut sim = Sim::new();
        for _ in 0..12 * 60 {
            sim.step();
        }
        let found = findings::detect(&sim);
        println!("{} findings", found.len());
        let t = std::time::Instant::now();
        let text = llm::chat(&cfg, &prompt(&sim, &found), true).expect("chat");
        println!("reply in {:.1}s", t.elapsed().as_secs_f32());
        let (headline, cards) = parse(&text, &all_refs(&sim)).expect("parse");
        println!("HEADLINE: {headline}");
        for c in cards {
            println!(
                "\n[{}] {:?} {} | {} | {:?}\n  mode: {}\n  why: {}\n  impact: {}\n  steps: {:?}\n  owner: {}\n  charts: {:?}",
                if c.kind == CardKind::Problem { "PROBLEM" } else { "WATCH" },
                c.level, c.title, c.component, c.equipment, c.failure_mode, c.explanation, c.impact, c.actions, c.owner, c.metrics
            );
        }
    }
}

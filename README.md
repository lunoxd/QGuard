# QGuard

A solution shape that fits well

Data layer: synthetic production logs, machine status/time-series, maintenance records, shift schedules, inspection results, material availability, and free-text issue notes.
Risk engine: anomaly detection or simple predictive models (e.g., rising vibration or temperature, repeated micro-stops, falling first-pass yield) producing a risk score per line or machine.
Impact scoring: convert risk into estimated cost, such as units lost, overtime, scrap, and delivery risk, so alerts are ranked by business impact rather than raw anomaly.
LLM layer: explains why an alert fired in plain language, summarizes issue notes, and answers questions like "Which line is most at risk this shift?"
Role-based views: manager sees plant-level risk and cost exposure; supervisor sees shift and line actions; maintenance sees machine-level diagnostics and a work-order suggestion.
Escalation workflow: acknowledge, assign, escalate if unresolved, and log outcomes.
Value metrics: simulated downtime avoided, response time reduced, and scrap reduction versus a baseline.

## Run (macOS)

Native Rust app (eframe/egui), no web view.

```sh
cp .env.example .env     # then add your Rapid Router key
cargo run --release      # start the app
cargo test               # offline tests
cargo test -- --ignored --nocapture   # live tests: downloads datasets, calls Rapid Router
```

Pages:
- **Overview**: the five-component test stack at a glance, and AI-written problem cards
  (grouped causes, likely failure mode, evidence, next steps, owner, live charts).
- **Production**: production quantity per stage, raw-material stock, staff attendance.
- **Machines**: live readings for fab equipment and both cryogenic test benches.
- **QPU testing**: test sequence, qubit map, pass criteria.
- **Simulation**: replay real datasets (Hugging Face, any CSV link, a CSV in a zip, or a local file);
  QGuard learns normal ranges, raises alerts, the AI writes them, and macOS shows a notification.

Plant data on the first four pages is simulated (`src/sim.rs`). Failure-mode knowledge comes from the
project's hardware notes (`src/knowledge.rs`). Every AI call goes through Rapid Router (`src/llm.rs`).

Simulation presets (all public, real data):
- IBM ibm_fez qubit T1 drift: `phanerozoic/qiskit-calibration-drift`
- Leeds dilution refrigerator log: doi 10.5518/1164 (CC-BY 4.0)
- MetroPT-3 compressor air leak: `knoveleng/metropt-tsad` (CC-BY 4.0)
- Cryogenic HEMT control pulses: Zenodo 12514181 (CC-BY 4.0)
- IBM backend noise: `sahilfarib/quantum-noise-transfer`
- AI4I 2020 milling failures: `TinchoARS/AI4I-2020-Predictive-Maintenance`

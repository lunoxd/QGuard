QGuard

AI-Powered Predictive Risk & Maintenance Intelligence Platform

QGuard is an AI-driven industrial risk monitoring and predictive maintenance platform designed to identify potential machine failures, estimate their business impact, and help manufacturing teams take preventive action before disruptions occur.

The platform combines machine data analytics, predictive risk scoring, and Large Language Models (LLMs) to transform raw production data into actionable operational insights.

⸻

1. System Architecture

QGuard consists of six core components:

1.1 Data Layer

Collects and processes production-related data to establish a comprehensive view of manufacturing operations.

Data Sources:

* Synthetic production logs.
* Machine status and time-series sensor data.
* Historical maintenance records.
* Employee shift schedules.
* Quality inspection results.
* Raw material availability.
* Free-text machine issue reports and maintenance notes.

1.2 Risk Engine

Identifies abnormal machine behavior and predicts potential operational risks using machine learning and statistical models.

Detection Capabilities:

* Rising machine vibration levels.
* Abnormal temperature fluctuations.
* Repeated machine micro-stops.
* Declining First-Pass Yield (FPY).
* Unusual production patterns.

Output:

* Risk score for each machine or production line.
* Anomaly classification.
* Potential failure indicators.
* Risk severity levels.

1.3 Business Impact Scoring

Converts technical anomalies into measurable business consequences.

Instead of prioritizing alerts based only on anomaly severity, QGuard evaluates their potential operational and financial impact.

Impact Factors:

* Estimated production units lost.
* Additional overtime costs.
* Material waste and scrap costs.
* Potential delivery delays.
* Production downtime exposure.

Output:
A prioritized risk ranking based on estimated business impact.

1.4 LLM Intelligence Layer

Integrates Large Language Models (LLMs) to make machine-generated insights understandable and actionable.

Key Capabilities:

* Explains why a particular alert was triggered.
* Summarizes maintenance records and issue reports.
* Generates human-readable risk explanations.
* Answers operational questions such as:
    * Which production line is most at risk this shift?
    * Why is Machine A classified as high risk?
    * What are the potential consequences of ignoring this alert?
    * Which machines require immediate attention?

1.5 Role-Based Dashboards

Provides different operational insights based on user roles and responsibilities.

User Role	Dashboard Capabilities
Plant Manager	Plant-wide risk overview, financial exposure, production health, and high-priority alerts.
Supervisor	Shift-level monitoring, production line risks, and recommended operational actions.
Maintenance Team	Machine-level diagnostics, failure indicators, maintenance history, and suggested work orders.

1.6 Escalation & Workflow Management

Provides a structured workflow for handling identified risks and ensuring accountability.

Workflow:

1. Alert Generation
2. Risk Acknowledgement
3. Issue Assignment
4. Maintenance Action
5. Escalation if Unresolved
6. Resolution and Outcome Logging

This ensures that critical alerts are tracked until resolution.

⸻

2. Key Features

* Predictive Risk Detection: Identifies potential machine failures before they cause major disruptions.
* Business Impact Analysis: Estimates financial and operational losses associated with machine risks.
* AI-Powered Explanations: Converts complex machine data into understandable insights.
* Intelligent Alert Prioritization: Ranks alerts according to business impact.
* Role-Based Access: Delivers relevant information to managers, supervisors, and maintenance teams.
* Automated Escalation: Tracks unresolved issues and facilitates timely intervention.
* Performance Analytics: Measures operational improvements against a baseline.

⸻

3. Performance & Value Metrics

QGuard evaluates its effectiveness using measurable operational indicators.

Metric	Description
Simulated Downtime Avoided	Estimated production downtime prevented through early intervention.
Response Time Reduction	Reduction in the time taken to acknowledge and respond to alerts.
Scrap Reduction	Decrease in material waste and defective production.
Risk Detection Accuracy	Effectiveness of identifying abnormal machine behavior.
Alert Resolution Time	Time required to resolve identified operational issues.

Performance is evaluated by comparing the QGuard-enabled workflow against a simulated baseline without predictive intervention.

⸻

4. Expected Outcome

QGuard aims to transform traditional reactive maintenance into proactive, intelligence-driven manufacturing operations.

By combining predictive analytics, business impact assessment, and LLM-powered explanations, the platform helps organizations:

* Minimize unexpected machine downtime.
* Reduce production losses and material waste.
* Improve maintenance response times.
* Prioritize critical operational risks.
* Make data-driven manufacturing decisions.

⸻

5. Project Vision

QGuard — Detect Early. Understand Risk. Prevent Loss.

Building a smarter manufacturing environment where operational risks are identified before they become costly production failures.

⸻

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

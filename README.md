# QGuard


QuantumGuard helps teams that assemble and test quantum processing units (QPUs) monitor machine health, check whether they have enough components for the day’s assembly plan, and review test results for each QPU.

**The current macOS app simulates the assembly line and two cryogenic test benches.** You can also replay recorded datasets. The app does not connect directly to factory machines or run tests on physical QPUs.

## Show the demo

Start with `cargo run`. The simulated plant opens with 20 healthy machines and monitors, enough stock and a full shift. No AI request is sent on startup. A scenario runs separately from this healthy plant.

1. Open **Scenarios** and choose **Weak wire bonds**. Expand **Test case** to show the expected result.
2. Select **Run scenario**. Click **View analysis** on the first warning or open **Alerts**. There is one silent popup per run. It closes after nine seconds.
3. Review the first warning, AI analysis and suggested checks. **Event history** keeps later readings together. Use **Analyze this event** for a separate explanation.
4. Return to **Scenarios** to see the test result. **End scenario** clears that run. Try **Stable test bench** to demonstrate a run without alerts.

Pick the AI model in the sidebar or on the **Scenarios** page (14 Rapid Router models; GPT-6 Luna `openai/gpt-6-luna` is the default). Each scenario analysis shows which model wrote it.

**AI predictions.** During a scenario the AI forecasts every few rows from the readings seen so far, before any rule alert fires. It reports unusual patterns ("Unusual pattern forming", "Limit likely") with a countdown to the limit; playback waits while it thinks. The chart's purple line marks when the AI flagged the fault, the dashed line where it expects the limit, the orange line the rule alert. Turn it off with the **Live** checkbox. Local rules detect unusual readings. Rapid Router explains the first alert when configured. If the service is unavailable, readings and test results still work.

## Five layers of the QPU line

**Layers** opens on **Layer 3 · Assembly**. Select any numbered layer to see its machines, monitors, raw materials and components. Select a machine in the diagram, then expand **10-minute trend** to see its shaded operating range. The five layers group related operations in this simulated superconducting QPU facility. Actual routing and limits depend on the facility.

| Layer | Machines and monitors | Example operating ranges |
| --- | --- | --- |
| 1 · Wafer prep | CLN-01 cleanroom monitor, EBL-01 e-beam lithography system | Room humidity 40–50%, beam current 0.95–1.05 nA |
| 2 · Coating & etch | SPT-01 niobium sputter system, EVP-01 junction evaporator, ICP-01 etcher | Sputter deposition 18–22 nm/min, evaporator oxidation pressure 4.8–5.2 mbar, etcher chuck 15–25 °C |
| 3 · Assembly | DCR-01 wafer dicing saw, FCB-01 flip-chip bonder, WB-01 wire bonder | Saw vibration 0–2.50 mm/s, bond force 95–105 N, alignment error 0–1.5 µm |
| 4 · Cooling | DR-01 and DR-02 dilution refrigerators, CMP-01 and CMP-02 pulse-tube compressors | Mixing chamber 5–15 mK, compressor cooling water outlet 10–25 °C |
| 5 · QPU tests | CTL-01 and CTL-02 control electronics, AMP-01 and AMP-02 cryogenic amplifiers, QPU-B1 and QPU-B2 qubit monitors, VNA-01 and VNA-02 network analyzers | Timing jitter 0–10 ps, TWPA gain 18–24 dB, median T1 80–250 µs |

### Raw materials and components

The inventory examples below use the fault-injection test fixture in `src/sim.rs`. Normal startup replenishes low and missing items. The simulated inventory compares stock against the production plan. A low-stock warning can appear even when the plan is covered. Each layer also shows specifications, reorder levels and scheduled deliveries.

| Layer | Material or component | On hand | Plan needs | Shortfall |
| --- | --- | ---: | ---: | ---: |
| 1 | Silicon wafers | 46 | 12 | — |
| 1 | Sapphire wafers | 9 | 4 | — |
| 1 | ZEP520A resist | 140 mL | 90 mL | — |
| 1 | PMMA A4 resist | 410 mL | 80 mL | — |
| 1 | Isopropanol | 24 L | 10 L | — |
| 2 | Niobium sputter target | 2 | 1 | — |
| 2 | Tantalum sputter target | 0 | 1 | **1 target** |
| 2 | Aluminium pellets | 380 g | 60 g | — |
| 2 | Junction-grade oxygen | 3 cylinders | 1 cylinder | — |
| 2 | Buffered oxide etch | 7.5 L | 3 L | — |
| 3 | Indium bump-bond wire | 35 g | 48 g | **13 g** |
| 3 | Copper sample holders | 7 | 6 | — |
| 4 | Liquid helium-4 | 420 L | 250 L | — |
| 4 | Helium-3 mixture | 18 L STP | 10 L STP | — |
| 5 | NbTi superconducting coax | 64 m | 30 m | — |
| 5 | Cryogenic attenuators | 22 | 16 | — |

### Before, during and after a sensor anomaly

- **Early warning** flags readings near a limit or trending toward a crossing within 30 minutes. The estimate uses a three-minute linear trend and a 30-second average. It assumes the trend continues.
- **Outside limits** identifies a current breach and shows the measured value and relevant limit. Equipment in planned maintenance is excluded.
- **Returned to range** lists completed excursions in the rolling ten-minute history, including duration, worst reading and time since recovery. Older events expire. A return to range alone cannot confirm a repair.

In the fault-injection test fixture, the simulation starts with CMP-02 cooling water near 23.8 °C and rising toward its 25 °C limit. Layer 4 shows an estimated crossing in about four minutes. Compare the compressor trend with DR-02 mixing chamber temperature and Layer 5’s QPU-B2 coherence readings. These projections estimate threshold crossings, not the probability of a machine failure.

## Monitoring a shift

Open **Alerts** to see **Predicted problems** in order of estimated time to the limit and **Current problems** in order of severity. Select **Show details** for readings and available AI advice. Choose **Open Layer** to see the affected machine or material. Shared staffing issues can affect multiple layers or the whole plant.

Each layer has a machine diagram. Select a machine to see its full name, readings and limits. Cooling and QPU testing have separate diagrams for each bench. Open **Production** to compare the number of passing QPUs with today’s target.

| Question | Where to look | What to check |
| --- | --- | --- |
| Are the machines healthy? | **Machines** | Check readings such as dicing saw vibration and flip-chip bonder force. Review each test bench’s dilution refrigerator, compressor, control electronics, and cryogenic amplifiers. |
| Do we have enough components to assemble the planned units? | **Production** | Compare stock on hand with planned quantities for items such as indium wire and copper sample holders. Check shortages and expected deliveries. |
| Is production on schedule? | **Production** | Review output by stage, staffing gaps, and counts of QPUs in testing, passed, or failed. |
| Which QPUs passed, and why did others fail? | **QPU tests** | Select a unit by serial number to see its batch, test bench, progress, and results against each pass criterion. Review overall yield across completed units. |

### Reading QPU test results

The simulated 24-qubit acceptance criteria require at least 22 working qubits, junction resistance spread at or below 3%, median T1 of at least 80 µs and median T2 of at least 60 µs. Minimum fidelities are 99.90% for single-qubit gates, 99.00% for two-qubit CZ gates and 97% for readout. For a failed check, **QPU tests** shows the measured value and the required limit.

The qubit map marks nonworking qubits with an ×. After the coherence stage, each working qubit displays its T1 in microseconds. Hover over a qubit to inspect its frequency and available coherence measurements.

### Investigating a problem

For example, if a QPU fails a coherence check, use **QPU tests** to identify the affected qubits and the bench that tested the unit. Open **Machines** to review that bench’s readings for abnormalities. A failed check alone does not establish the cause.

With Rapid Router configured, **Alerts** adds AI explanations and suggested next steps. Open **Ask AI** with `⌘K` to ask questions about the current data, such as “Which materials are short for today’s plan?” or “What warnings are active on bench 2?” Basic checks remain available without AI.

## Run on macOS

QuantumGuard is a native Rust desktop app built with eframe and egui. With Rust and Cargo installed, run the following from the project root.

```sh
cargo run --release
```

To enable AI features, copy `.env.example` to `.env` if you do not already have one, set `RAPID_ROUTER_API_KEY`, and restart the app.

```sh
cargo test                            # Offline tests
cargo test -- --ignored --nocapture   # Live tests download datasets and call Rapid Router
```

## Try a simulated incident

Open **Scenarios**, select **Compressor heat rise** and click **Run scenario**. You can also start this example directly with `cargo run -- --demo`. A run covers 180 simulated seconds in 36 seconds at the default speed. Use **Pause**, **Skip to end** or **Play again** to inspect or repeat it.

| Scenario | First signal | Process limit |
| --- | --- | --- |
| Compressor heat rise | CMP-02 water temperature rises | DR-02 mixing chamber reaches 15 mK |
| Dicing saw overheating | DCR-01 coolant flow drops | Spindle reaches 32 °C |
| Chip alignment drift | FCB-01 alignment error increases | Bond force falls to 95 N |
| Amplifier gain loss | AMP-01 TWPA gain falls | QPU-B1 readout error reaches 3% |
| Weak wire bonds | WB-01 tool vibration increases | Pull strength reaches 30 mN |
| Signal tester drift | VNA-01 cable loss rises | Resonance shift reaches 2 MHz |
| Stable test bench | Normal fluctuations | No alert expected |

QuantumGuard learns a baseline from the first 30 samples. Three consecutive readings outside that range trigger a sensor alert. In each simulated fault, the second signal changes later and reaches its process limit. QuantumGuard reports the observed lead time and shows **Back in range** after nine consecutive normal samples on both sensors. The lead time is measured during playback and does not guarantee future performance.

The seven [scenario definitions and acceptance checks](src/scenarios.rs) are part of the source. Run `cargo test --offline demo_checks` for popup, recovery and prediction tests. Run `cargo test --offline healthy_shift_stays_quiet` for the one-hour startup check.

Run `cargo test --offline` for scenario and layout checks. The optional `cargo test live_scenario_explanation -- --ignored` sends a simulated cooling alert to the configured AI service.

## Run a recorded heat rise

Choose **Scenarios → Recorded heat rise → Run scenario** or use `cargo run -- --warming`. The included recording plays in 60 seconds at 20 samples per second. It covers about ten hours of a cryostat experiment. The first 250 samples establish the baseline. With the default settings, the mixing chamber peaks at 91.47 mK, then returns to range. Five alerts mark deviations across two sensors. The experiment does not establish a hardware failure.

[leeds-warming.csv](assets/leeds-warming.csv) contains five columns from data records 7,901–9,100 of `log 210614 132824.csv`, with instrument padding removed. Source data by Matthew Vaughan et al. (2022), University of Leeds, [Directed delivery of terahertz frequency radiation within a dry 3He dilution refrigerator](https://doi.org/10.5518/1164), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). No download is needed for this example.

## Other recorded data

Use **Scenarios** to load a preset, a Hugging Face dataset, a CSV link, a zipped CSV, or a local file. QuantumGuard learns normal ranges from the data and flags unusual readings during playback.

The simulated plant is defined in [src/sim.rs](src/sim.rs). Hardware failure descriptions come from [src/knowledge.rs](src/knowledge.rs), and AI requests go through [src/llm.rs](src/llm.rs).

### Public dataset presets

- IBM ibm_fez qubit T1 drift: `phanerozoic/qiskit-calibration-drift`
- Leeds dilution refrigerator log: doi 10.5518/1164 (CC-BY 4.0)
- MetroPT-3 compressor air leak: `knoveleng/metropt-tsad` (CC-BY 4.0)
- Cryogenic HEMT control pulses: Zenodo 12514181 (CC-BY 4.0)
- IBM backend noise: `sahilfarib/quantum-noise-transfer`
- AI4I 2020 milling failures: `TinchoARS/AI4I-2020-Predictive-Maintenance`

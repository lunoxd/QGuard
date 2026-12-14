# QuantumGuard

QuantumGuard helps teams that assemble and test quantum processing units (QPUs) monitor machine health, check whether they have enough components for the day’s assembly plan, and review test results for each QPU.

**The current macOS app simulates the assembly line and two cryogenic test benches.** You can also replay recorded datasets. The app does not connect directly to factory machines or run tests on physical QPUs.

## Five layers of the QPU line

**Layers** opens on **Layer 3 · Assembly**. Select any numbered layer to see its machines, monitors, raw materials and components. Select a machine for ten-minute charts with shaded operating ranges. The five layers group related operations in this simulated superconducting QPU facility. Actual routing and limits depend on the facility.

| Layer | Machines and monitors | Example operating ranges |
| --- | --- | --- |
| 1 · Wafer prep | CLN-01 cleanroom monitor, EBL-01 e-beam lithography system | Room humidity 40–50%, beam current 0.95–1.05 nA |
| 2 · Films & etch | SPT-01 niobium sputter system, EVP-01 junction evaporator, ICP-01 etcher | Sputter deposition 18–22 nm/min, evaporator oxidation pressure 4.8–5.2 mbar, etcher chuck 15–25 °C |
| 3 · Assembly | DCR-01 wafer dicing saw, FCB-01 flip-chip bonder | Saw vibration 0–2.50 mm/s, bond force 95–105 N, alignment error 0–1.5 µm |
| 4 · Cryogenics | DR-01 and DR-02 dilution refrigerators, CMP-01 and CMP-02 pulse-tube compressors | Mixing chamber 5–15 mK, compressor cooling water outlet 10–25 °C |
| 5 · QPU tests | CTL-01 and CTL-02 control electronics, AMP-01 and AMP-02 cryogenic amplifiers, QPU-B1 and QPU-B2 qubit monitors | Timing jitter 0–10 ps, TWPA gain 18–24 dB, median T1 80–250 µs |

### Raw materials and components

The simulated inventory compares stock against the production plan. A low-stock warning can appear even when the plan is covered. Each layer also shows specifications, reorder levels and scheduled deliveries.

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

For example, the simulation starts with CMP-02 cooling water near 23.8 °C and rising toward its 25 °C limit. Layer 4 shows an estimated crossing in about four minutes. Compare the compressor trend with DR-02 mixing chamber temperature and Layer 5’s QPU-B2 coherence readings. These projections estimate threshold crossings, not the probability of a machine failure.

## Monitoring a shift

Open **Now** to see current problems, early warnings, and how many QPUs have passed testing against the daily target.

| Question | Where to look | What to check |
| --- | --- | --- |
| Are the machines healthy? | **Equipment** | Check readings such as dicing saw vibration and flip-chip bonder force. Review each test bench’s dilution refrigerator, compressor, control electronics, and cryogenic amplifiers. |
| Do we have enough components to assemble the planned units? | **Line** | Compare stock on hand with planned quantities for items such as indium wire and copper sample holders. Check shortages and expected deliveries. |
| Is production on schedule? | **Line** | Review output by stage, staffing gaps, and counts of QPUs in testing, passed, or failed. |
| Which QPUs passed, and why did others fail? | **Testing** | Select a unit by serial number to see its batch, test bench, progress, and results against each pass criterion. Review overall yield across completed units. |

### Reading QPU test results

The simulated 24-qubit acceptance criteria require at least 22 working qubits, junction resistance spread at or below 3%, median T1 of at least 80 µs and median T2 of at least 60 µs. Minimum fidelities are 99.90% for single-qubit gates, 99.00% for two-qubit CZ gates and 97% for readout. For a failed check, **Testing** shows the measured value and the required limit.

The qubit map marks nonworking qubits with an ×. After the coherence stage, each working qubit displays its T1 in microseconds. Hover over a qubit to inspect its frequency and available coherence measurements.

### Investigating a problem

For example, if a QPU fails a coherence check, use **Testing** to identify the affected qubits and the bench that tested the unit. Open **Equipment** to review that bench’s readings for abnormalities. A failed check alone does not establish the cause.

With Rapid Router configured, **Now** adds AI explanations and suggested next steps. Open **Ask** with `⌘K` to ask questions about the current data, such as “Which materials are short for today’s plan?” or “What warnings are active on bench 2?” Basic checks remain available without AI.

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

## Replay recorded data

Use **Replay** to load a preset, a Hugging Face dataset, a CSV link, a zipped CSV, or a local file. QuantumGuard learns normal ranges from the data and flags unusual readings during playback.

The simulated plant is defined in [src/sim.rs](src/sim.rs). Hardware failure descriptions come from [src/knowledge.rs](src/knowledge.rs), and AI requests go through [src/llm.rs](src/llm.rs).

### Public dataset presets

- IBM ibm_fez qubit T1 drift: `phanerozoic/qiskit-calibration-drift`
- Leeds dilution refrigerator log: doi 10.5518/1164 (CC-BY 4.0)
- MetroPT-3 compressor air leak: `knoveleng/metropt-tsad` (CC-BY 4.0)
- Cryogenic HEMT control pulses: Zenodo 12514181 (CC-BY 4.0)
- IBM backend noise: `sahilfarib/quantum-noise-transfer`
- AI4I 2020 milling failures: `TinchoARS/AI4I-2020-Predictive-Maintenance`

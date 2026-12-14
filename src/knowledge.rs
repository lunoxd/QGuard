//! Failure modes for each hardware component, condensed from the project's
//! "Quantum Computing: top 5 hardware components" research notes.
//! Sent to the AI so it can name the likely failure mode behind a symptom.

pub const FAILURE_MODES: &str = r#"
QUANTUM PROCESSING UNIT (QPU) — qubits encode, store and process data.
- Environmental noise: thermal noise (heat), electromagnetic radiation, vibration and cosmic rays decohere qubits (shorter T1/T2).
- Results: errors in quantum operations, crosstalk between qubits (ZZ crosstalk), measurement (readout) errors.
- Gate failures: bit flips, phase flips or both during gates; imperfect control pulses and crosstalk apply the wrong rotation or entangle unintended qubits; two-qubit gates fail more often than single-qubit gates; measurement and idling errors during mid-circuit measurement.

DILUTION REFRIGERATOR (cryogenic cooling, base temperature ~10 mK).
- Vacuum jacket loss (thermal shorting): leak in a weld, O-ring or feedthrough destroys the insulating vacuum (OVC pressure rises); gases freeze on cold surfaces and heat loads rise fast.
- Ice plugs and line blockages: moisture, nitrogen or air in the helium circulation freezes, blocks flow (He-3 circulation drops) and causes pressure spikes upstream.
- Cold head / cryocooler mechanical wear: pulse-tube or GM seal wear causes helium blow-by and lost cooling power until base temperature drifts above 10–20 mK.
- Magnet quench (superconducting systems): sudden resistive heating and boil-off.
- Thermal contraction stress (CTE mismatch): joints crack or delaminate on cooldown, giving open circuits or vacuum leaks.
- Time to critical failure: seconds to minutes. Recovery: days to weeks (warm-up, purge, cooldown).

CRYOGENIC COMPRESSOR (helium compressor for the pulse tube; environmental cooling side).
- Heat exchanger fouling: scale or deposits on the cooling-water side insulate heat transfer, cooling water out runs hot, compressor works harder, head pressure rises, eventually a high-pressure or over-temperature cutout. Less cooling power reaches the cryostat.
- Refrigerant/helium leaks and charge imbalance: supply/return pressure drift.
- Compressor mechanical/electrical failure: lubrication starvation, voltage imbalance, motor current anomalies.
- Airflow/fluid flow restrictions: clogged strainers or pump airlocks cause rapid overheating.
- Sensor drift and control loops: faulty thermistors or stuck valves cause short-cycling.
- Time to critical failure: minutes to hours (gradual thermal rise). Recovery: hours to days.

QUANTUM CONTROL ELECTRONICS (room-temperature and cryogenic pulse generation, FPGA control and real-time decoding).
- Readout assignment and discriminator drift: amplifier gain and phase offsets drift over hours, so |0> is misclassified as |1>.
- Thermal (Johnson–Nyquist) noise leakage: poor attenuation or thermal anchoring on coax lets room-temperature noise reach the qubits (T1/T2 decay).
- Pulse distortion and crosstalk: DAC bandwidth/impedance limits distort pulses (under/over-rotation); tight wiring drives neighbouring qubits.
- Timing jitter and synchronisation drift: nanosecond mismatches between control pulses and readout windows degrade gate fidelity.
- Real-time latency bottlenecks: if the FPGA/ASIC decode-and-feedback loop is too slow, errors accumulate faster than error correction fixes them (QEC decode latency must stay within budget).
- Hardware faults: signal integrity, ground loops/EMI, solder and capacitor fatigue from thermal cycling, single-point sensor faults, bit flips in classical memory.

CRYOGENIC AMPLIFIERS (TWPA/JPA at mK, HEMT at 4 K) on the readout chain.
- Gain drift or loss (e.g. TWPA pump drift, HEMT bias) lowers readout signal-to-noise ratio and raises readout (measurement) error.
- Rising noise temperature degrades readout fidelity.
- High-power readout can cause measurement-induced leakage out of the computational states.

CLASSICAL CONTROL AND ERROR CORRECTION.
- Exceeding the error threshold: if physical error rates are too high, error correction adds more errors than it removes.
- Correlated and multi-qubit errors cause the decoder to apply the wrong correction (logical failure).
- Decoder latency bottlenecks: syndrome decoding must finish before the qubits decohere (T1, T2).
"#;

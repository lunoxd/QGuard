//! Synthetic plant data for a superconducting QPU production line.
//!
//! Everything here is simulated. `Sim::step` advances the plant by one second:
//! machine sensors move (one dilution refrigerator is slowly warming up), and
//! QPUs in test move through the test sequence and get a pass/fail result.

use std::collections::VecDeque;

use crate::theme::Level;

pub const HISTORY_SECS: usize = 600;

// ---------------------------------------------------------------- random

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    /// Uniform in [0, 1).
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f64()
    }
    /// Approximately normal, mean 0, standard deviation 1.
    pub fn normal(&mut self) -> f64 {
        (0..6).map(|_| self.f64()).sum::<f64>() - 3.0
    }
}

// ---------------------------------------------------------------- materials

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Stock {
    Out,
    Short,
    Low,
    Available,
}

impl Stock {
    pub fn label(self) -> &'static str {
        match self {
            Stock::Out => "Out of stock",
            Stock::Short => "Short for plan",
            Stock::Low => "Low",
            Stock::Available => "Available",
        }
    }
    pub fn level(self) -> Level {
        match self {
            Stock::Out => Level::Critical,
            Stock::Short => Level::Serious,
            Stock::Low => Level::Warning,
            Stock::Available => Level::Good,
        }
    }
}

pub struct Material {
    pub name: &'static str,
    pub spec: &'static str,
    pub unit: &'static str,
    pub on_hand: f64,
    /// Quantity the current production plan needs.
    pub needed: f64,
    pub reorder_at: f64,
    pub next_delivery: Option<&'static str>,
}

impl Material {
    pub fn stock(&self) -> Stock {
        if self.on_hand <= 0.0 {
            Stock::Out
        } else if self.on_hand < self.needed {
            Stock::Short
        } else if self.on_hand < self.reorder_at {
            Stock::Low
        } else {
            Stock::Available
        }
    }
}

fn materials() -> Vec<Material> {
    let m = |name, spec, unit, on_hand, needed, reorder_at, next_delivery| Material {
        name,
        spec,
        unit,
        on_hand,
        needed,
        reorder_at,
        next_delivery,
    };
    vec![
        m("Silicon wafers", "100 mm, float-zone, >10 kΩ·cm", "pcs", 46.0, 12.0, 20.0, Some("22 Dec")),
        m("Sapphire wafers", "100 mm, C-plane, double-side polished", "pcs", 9.0, 4.0, 10.0, Some("19 Dec")),
        m("Niobium sputter target", "99.95 %, 3 in", "pcs", 2.0, 1.0, 1.0, None),
        m("Tantalum sputter target", "99.99 %, 3 in", "pcs", 0.0, 1.0, 1.0, Some("16 Dec")),
        m("Aluminium pellets", "99.999 %, e-beam evaporation", "g", 380.0, 60.0, 100.0, None),
        m("Oxygen, junction grade", "99.999 %, static oxidation", "cyl", 3.0, 1.0, 2.0, None),
        m("E-beam resist ZEP520A", "Positive tone", "mL", 140.0, 90.0, 150.0, Some("18 Dec")),
        m("PMMA A4 resist", "950K, Dolan bridge layer", "mL", 410.0, 80.0, 100.0, None),
        m("Buffered oxide etch", "6:1 HF", "L", 7.5, 3.0, 4.0, None),
        m("Isopropanol", "Semiconductor grade", "L", 24.0, 10.0, 15.0, None),
        m("Indium bump-bond wire", "99.99 %, 0.5 mm", "g", 35.0, 48.0, 50.0, Some("17 Dec")),
        m("Liquid helium-4", "For pre-cooling and probe dewars", "L", 420.0, 250.0, 300.0, Some("15 Dec")),
        m("Helium-3 mixture", "Dilution refrigerator charge", "L STP", 18.0, 10.0, 20.0, Some("Feb")),
        m("NbTi superconducting coax", "0.86 mm, cryostat wiring", "m", 64.0, 30.0, 25.0, None),
        m("Cryogenic attenuators", "20 dB, DC–18 GHz", "pcs", 22.0, 16.0, 12.0, None),
        m("OFHC copper sample holders", "Gold-plated, 24-qubit package", "pcs", 7.0, 6.0, 6.0, Some("20 Dec")),
    ]
}

// ---------------------------------------------------------------- staff

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Attendance {
    Present,
    Late,
    Absent,
    OnLeave,
}

impl Attendance {
    pub fn label(self) -> &'static str {
        match self {
            Attendance::Present => "Present",
            Attendance::Late => "Late",
            Attendance::Absent => "Absent",
            Attendance::OnLeave => "On leave",
        }
    }
    pub fn level(self) -> Level {
        match self {
            Attendance::Present => Level::Good,
            Attendance::Late => Level::Warning,
            Attendance::Absent => Level::Critical,
            Attendance::OnLeave => Level::Neutral,
        }
    }
    pub fn on_site(self) -> bool {
        matches!(self, Attendance::Present | Attendance::Late)
    }
}

pub struct StaffMember {
    pub name: &'static str,
    pub role: &'static str,
    pub area: &'static str,
    pub attendance: Attendance,
    pub check_in: Option<&'static str>,
}

pub struct AreaCoverage {
    pub area: &'static str,
    pub required: usize,
}


fn staff() -> Vec<StaffMember> {
    use Attendance::*;
    let s = |name, role, area, attendance, check_in| StaffMember {
        name,
        role,
        area,
        attendance,
        check_in,
    };
    vec![
        s("Meera Nair", "Shift supervisor", "Floor", Present, Some("05:48")),
        s("Aarav Mehta", "E-beam lithography operator", "Lithography", Present, Some("05:52")),
        s("Ananya Iyer", "E-beam lithography operator", "Lithography", Absent, None),
        s("Rohan Desai", "Thin-film deposition technician", "Deposition", Present, Some("05:55")),
        s("Sneha Kulkarni", "Junction process engineer", "Deposition", Late, Some("06:41")),
        s("Kabir Singh", "Etch technician", "Etch", OnLeave, None),
        s("Vikram Rao", "Cleanroom technician", "Etch", Present, Some("05:58")),
        s("Arjun Pillai", "Dicing and bonding technician", "Back-end", Present, Some("05:50")),
        s("Divya Menon", "Packaging technician", "Back-end", Present, Some("06:02")),
        s("Priya Raman", "Cryogenics engineer", "Cryo test", Present, Some("05:45")),
        s("Farhan Qureshi", "Qubit test engineer", "Cryo test", Absent, None),
        s("Lakshmi Krishnan", "Microwave engineer", "Cryo test", Present, Some("05:57")),
        s("Siddharth Bose", "Maintenance technician", "Maintenance", Present, Some("05:40")),
        s("Neha Joshi", "QA inspector", "Quality", Present, Some("06:00")),
        s("Ishaan Chatterjee", "Stores and materials", "Stores", Late, Some("06:25")),
        s("Kavya Reddy", "Process engineer", "Lithography", Present, Some("05:53")),
    ]
}

fn coverage() -> Vec<AreaCoverage> {
    [
        ("Lithography", 3),
        ("Deposition", 2),
        ("Etch", 2),
        ("Back-end", 2),
        ("Cryo test", 3),
        ("Maintenance", 1),
        ("Quality", 1),
        ("Stores", 1),
    ]
    .into_iter()
    .map(|(area, required)| AreaCoverage { area, required })
    .collect()
}

// ---------------------------------------------------------------- machines

pub struct Metric {
    pub label: &'static str,
    pub unit: &'static str,
    pub decimals: usize,
    /// Normal operating range.
    pub lo: f64,
    pub hi: f64,
    base: f64,
    noise: f64,
    /// Change of the underlying level per second (a slow fault developing).
    drift: f64,
    /// Level the drift stops at.
    limit: f64,
    pub value: f64,
    /// (seconds since start, value)
    pub history: VecDeque<[f64; 2]>,
}

impl Metric {
    fn new(label: &'static str, unit: &'static str, decimals: usize, lo: f64, hi: f64, base: f64, noise: f64) -> Self {
        Self {
            label,
            unit,
            decimals,
            lo,
            hi,
            base,
            noise,
            drift: 0.0,
            limit: base,
            value: base,
            history: VecDeque::with_capacity(HISTORY_SECS + 1),
        }
    }
    fn drifting(mut self, per_sec: f64, limit: f64) -> Self {
        self.drift = per_sec;
        self.limit = limit;
        self
    }
    fn step(&mut self, t: f64, rng: &mut Rng) {
        if self.drift > 0.0 {
            self.base = (self.base + self.drift).min(self.limit);
        } else if self.drift < 0.0 {
            self.base = (self.base + self.drift).max(self.limit);
        }
        self.value = self.base + self.noise * rng.normal();
        self.history.push_back([t, self.value]);
        while self.history.len() > HISTORY_SECS {
            self.history.pop_front();
        }
    }
    pub fn level(&self) -> Level {
        let span = self.hi - self.lo;
        let out = if self.value > self.hi {
            (self.value - self.hi) / span
        } else if self.value < self.lo {
            (self.lo - self.value) / span
        } else {
            return Level::Good;
        };
        if out > 0.15 { Level::Critical } else { Level::Warning }
    }
    pub fn fmt(&self, v: f64) -> String {
        format!("{:.*} {}", self.decimals, v, self.unit)
    }
    /// Least-squares slope over the last `secs` seconds, in units per minute.
    pub fn slope_per_min(&self, secs: usize) -> f64 {
        let n = self.history.len().min(secs);
        if n < 10 {
            return 0.0;
        }
        let pts: Vec<_> = self.history.iter().skip(self.history.len() - n).collect();
        let mx = pts.iter().map(|p| p[0]).sum::<f64>() / n as f64;
        let my = pts.iter().map(|p| p[1]).sum::<f64>() / n as f64;
        let (mut sxy, mut sxx) = (0.0, 0.0);
        for p in pts {
            sxy += (p[0] - mx) * (p[1] - my);
            sxx += (p[0] - mx).powi(2);
        }
        if sxx == 0.0 { 0.0 } else { sxy / sxx * 60.0 }
    }
    /// Minutes until the smoothed trend leaves the normal range, if it is heading out.
    pub fn minutes_to_limit(&self) -> Option<f64> {
        let slope = self.slope_per_min(180);
        let span = self.hi - self.lo;
        // Only trends that would cross a quarter of the range in an hour count;
        // smaller slopes over three minutes are sensor noise.
        if slope.abs() * 60.0 < 0.25 * span {
            return None;
        }
        let recent = self.history.iter().rev().take(30).map(|p| p[1]).sum::<f64>()
            / self.history.len().clamp(1, 30) as f64;
        let to = if slope > 0.0 { self.hi - recent } else { recent - self.lo };
        let eta = to / slope.abs();
        (to > 0.0 && eta <= 90.0).then_some(eta)
    }
}

/// The five hardware components of the test stack, plus fab equipment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Component {
    Qpu,
    DilutionRefrigerator,
    CryoCompressor,
    ControlElectronics,
    CryoAmplifier,
    Fab,
}

impl Component {
    pub const STACK: [Component; 5] = [
        Component::Qpu,
        Component::DilutionRefrigerator,
        Component::CryoCompressor,
        Component::ControlElectronics,
        Component::CryoAmplifier,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Component::Qpu => "Quantum processing unit",
            Component::DilutionRefrigerator => "Dilution refrigerator",
            Component::CryoCompressor => "Cryogenic compressor",
            Component::ControlElectronics => "Control electronics",
            Component::CryoAmplifier => "Cryogenic amplifiers",
            Component::Fab => "Fab and back-end equipment",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MachineState {
    Running,
    Warning,
    Fault,
    Maintenance,
}

impl MachineState {
    pub fn level(self) -> Level {
        match self {
            MachineState::Running => Level::Good,
            MachineState::Warning => Level::Warning,
            MachineState::Fault => Level::Critical,
            MachineState::Maintenance => Level::Neutral,
        }
    }
}

pub struct Machine {
    pub id: &'static str,
    pub name: &'static str,
    pub area: &'static str,
    /// Group on the Machines page: "Fab and back-end", "Test bench 1", …
    pub group: &'static str,
    pub component: Component,
    pub maintenance: bool,
    pub output_label: &'static str,
    pub output_today: u32,
    pub metrics: Vec<Metric>,
}

impl Machine {
    pub fn state(&self) -> MachineState {
        if self.maintenance {
            return MachineState::Maintenance;
        }
        match self.metrics.iter().map(Metric::level).max() {
            Some(Level::Critical) => MachineState::Fault,
            Some(Level::Warning) => MachineState::Warning,
            _ => MachineState::Running,
        }
    }
    /// The metric shown on the overview tile: the worst one, else the first.
    pub fn headline(&self) -> &Metric {
        self.metrics
            .iter()
            .max_by_key(|m| m.level())
            .filter(|m| m.level() != Level::Good)
            .unwrap_or(&self.metrics[0])
    }
    pub fn metric(&self, label: &str) -> Option<&Metric> {
        self.metrics.iter().find(|m| m.label == label)
    }
    fn metric_mut(&mut self, label: &str) -> &mut Metric {
        self.metrics.iter_mut().find(|m| m.label == label).expect("unknown metric")
    }
}

pub const FAB_GROUP: &str = "Fab and back-end";

fn machines() -> Vec<Machine> {
    use Component::*;
    let mk = |id, name, area, group, component, output_label, output_today, metrics| Machine {
        id,
        name,
        area,
        group,
        component,
        maintenance: false,
        output_label,
        output_today,
        metrics,
    };
    let fab = |id, name, area, output_label, output_today, metrics| {
        mk(id, name, area, FAB_GROUP, Fab, output_label, output_today, metrics)
    };
    let mut list = vec![
        fab("WB-01", "Ultrasonic wire bonder", "Back-end", "wires bonded", 432, vec![
            Metric::new("Tool vibration", "µm", 2, 0.4, 1.2, 0.8, 0.01),
            Metric::new("Bond pull strength", "mN", 1, 30., 60., 45., 0.3),
            Metric::new("Tool temperature", "°C", 1, 20., 40., 29., 0.2),
        ]),
        fab("EBL-01", "E-beam lithography", "Lithography", "wafers written", 3, vec![
            Metric::new("Stage temperature", "°C", 3, 21.95, 22.05, 22.0, 0.006),
            Metric::new("Column vacuum", "×10⁻⁷ mbar", 2, 0.5, 3.0, 1.4, 0.05),
            Metric::new("Beam current", "nA", 2, 0.95, 1.05, 1.0, 0.004),
            Metric::new("Stage drift", "nm/min", 1, 0.0, 5.0, 1.8, 0.3),
        ]),
        fab("SPT-01", "Niobium sputter system", "Deposition", "wafers coated", 4, vec![
            Metric::new("Base pressure", "×10⁻⁸ Torr", 2, 0.5, 5.0, 2.1, 0.08),
            Metric::new("Substrate temperature", "°C", 1, 18.0, 25.0, 21.5, 0.2),
            Metric::new("DC power", "W", 0, 380.0, 420.0, 400.0, 2.0),
            Metric::new("Deposition rate", "nm/min", 1, 18.0, 22.0, 20.1, 0.25),
        ]),
        fab("EVP-01", "Junction evaporator (Al/AlOx)", "Deposition", "wafers", 2, vec![
            Metric::new("Chamber pressure", "×10⁻⁸ Torr", 2, 0.5, 6.0, 3.2, 0.1),
            Metric::new("Crucible temperature", "°C", 0, 1150.0, 1250.0, 1205.0, 4.0),
            Metric::new("Deposition rate", "Å/s", 2, 0.9, 1.1, 1.0, 0.012),
            Metric::new("Oxidation pressure", "mbar", 2, 4.8, 5.2, 5.0, 0.02),
        ]),
        fab("ICP-01", "ICP etcher", "Etch", "wafers etched", 0, vec![
            Metric::new("Chuck temperature", "°C", 1, 15.0, 25.0, 20.0, 0.1),
            Metric::new("RF power", "W", 0, 0.0, 300.0, 0.0, 0.0),
            Metric::new("Chamber pressure", "mTorr", 2, 0.0, 20.0, 0.4, 0.02),
        ]),
        fab("DCR-01", "Wafer dicing saw", "Back-end", "dies cut", 96, vec![
            Metric::new("Spindle speed", "krpm", 1, 29.5, 30.5, 30.0, 0.05),
            Metric::new("Spindle temperature", "°C", 1, 20.0, 32.0, 30.4, 0.25),
            Metric::new("Vibration", "mm/s", 2, 0.0, 2.5, 2.35, 0.09).drifting(0.0006, 3.4),
            Metric::new("Coolant flow", "L/min", 2, 1.4, 1.8, 1.6, 0.02),
        ]),
        fab("FCB-01", "Flip-chip bonder", "Back-end", "chips bonded", 5, vec![
            Metric::new("Bond head temperature", "°C", 1, 145.0, 155.0, 150.0, 0.4),
            Metric::new("Bond force", "N", 1, 95.0, 105.0, 100.0, 0.6),
            Metric::new("Alignment error", "µm", 2, 0.0, 1.5, 0.6, 0.08),
        ]),
        fab("CLN-01", "Cleanroom environment", "Fab", "hours in spec", 7, vec![
            Metric::new("Air temperature", "°C", 2, 20.5, 21.5, 21.0, 0.04),
            Metric::new("Relative humidity", "%", 1, 40.0, 50.0, 44.0, 0.3),
            Metric::new("Particles ≥0.5 µm", "per m³", 0, 0.0, 3520.0, 1400.0, 120.0),
        ]),
    ];

    // Two cryogenic test benches, each the full five-component stack.
    // Bench 2's compressor cooling water is warming (heat-exchanger fouling);
    // that warms the fridge, which shortens qubit T1 (coupled in `couple`).
    // Bench 1's TWPA amplifier gain is sagging, which raises readout error.
    for (b, water0, water_drift, twpa_drift, latency0) in [
        (1, 17.5, 0.0, -0.0028, 0.62),
        (2, 21.3, 0.0045, 0.0, 0.90),
    ] {
        let (group, area) = if b == 1 { ("Test bench 1", "Cryo test") } else { ("Test bench 2", "Cryo test") };
        // Built once at startup, so leaking these few short strings is fine.
        let id = |p: &str| -> &'static str { Box::leak(format!("{p}-0{b}").into_boxed_str()) };
        let name = |p: &str| -> &'static str { Box::leak(format!("{p} {b}").into_boxed_str()) };
        list.push(mk(id("VNA"), name("Vector network analyzer"), area, group, ControlElectronics, "sweeps", 46 * b, vec![
            Metric::new("Cable loss", "dB", 2, 0., 3., 1.2, 0.01),
            Metric::new("Resonance shift", "MHz", 2, 0., 2., 0.5, 0.01),
            Metric::new("Reference temperature", "°C", 1, 18., 26., 22., 0.1),
        ]));
        list.push(mk(id("DR"), name("Dilution refrigerator"), area, group, DilutionRefrigerator, "QPUs tested", 3 - b, vec![
            Metric::new("Mixing chamber", "mK", 2, 5.0, 15.0, 9.6, 0.15),
            Metric::new("4 K stage", "K", 2, 3.0, 4.5, 3.6, 0.02),
            Metric::new("Still pressure", "mbar", 3, 0.05, 0.20, 0.12, 0.003),
            Metric::new("Vacuum jacket (OVC)", "×10⁻⁶ mbar", 2, 0.0, 5.0, 0.8, 0.04),
            Metric::new("He-3 circulation", "µmol/s", 0, 400.0, 700.0, 560.0, 6.0),
        ]));
        list.push(mk(id("CMP"), name("Pulse-tube compressor"), area, group, CryoCompressor, "hours running", 1460 + 300 * b, vec![
            Metric::new("Helium supply pressure", "bar", 2, 18.0, 22.0, 20.2, 0.05),
            Metric::new("Helium return pressure", "bar", 2, 6.0, 9.0, 7.4, 0.04),
            Metric::new("Cooling water out", "°C", 1, 10.0, 25.0, water0, 0.12)
                .drifting(water_drift, 30.0),
            Metric::new("Motor current", "A", 1, 10.0, 16.0, 13.1, 0.1),
        ]));
        list.push(mk(id("CTL"), name("Control electronics"), area, group, ControlElectronics, "experiments run", 140 * b, vec![
            Metric::new("Clock sync drift", "ps", 2, 0.0, 5.0, 1.2, 0.15),
            Metric::new("Pulse timing jitter", "ps", 1, 0.0, 10.0, 3.1, 0.3),
            Metric::new("DAC amplitude error", "%", 2, 0.0, 0.5, 0.15, 0.02),
            Metric::new("QEC decode latency", "µs", 2, 0.0, 1.0, latency0, 0.03),
        ]));
        list.push(mk(id("AMP"), name("Cryogenic amplifiers"), area, group, CryoAmplifier, "readout lines", 6, vec![
            Metric::new("HEMT gain", "dB", 1, 38.0, 42.0, 40.1, 0.1),
            Metric::new("HEMT noise temperature", "K", 2, 0.0, 6.0, 3.4, 0.05),
            Metric::new("TWPA gain", "dB", 1, 18.0, 24.0, if b == 1 { 21.6 } else { 21.2 }, 0.15)
                .drifting(twpa_drift, 15.5),
            Metric::new("Readout SNR", "dB", 1, 8.0, 20.0, 11.5, 0.2),
        ]));
        list.push(mk(Box::leak(format!("QPU-B{b}").into_boxed_str()), name("Qubit health, bench"), area, group, Qpu, "circuits run", 900 * b, vec![
            Metric::new("Median T1", "µs", 0, 80.0, 250.0, 112.0, 2.0),
            Metric::new("Two-qubit gate error", "%", 2, 0.0, 1.0, 0.55, 0.03),
            Metric::new("Readout error", "%", 2, 0.0, 3.0, 1.4, 0.08),
            Metric::new("ZZ crosstalk", "kHz", 0, 0.0, 50.0, 24.0, 1.5),
        ]));
    }
    list.iter_mut().find(|m| m.id == "ICP-01").unwrap().maintenance = true;
    list
}

/// Physical links between readings, applied before each step:
/// compressor water → fridge temperature → qubit T1 and gate error;
/// TWPA gain → readout SNR and readout error.
fn couple(machines: &mut [Machine]) {
    for b in 1..=2 {
        let get = |ms: &[Machine], id: String, label: &str| {
            ms.iter().find(|m| m.id == id).and_then(|m| m.metric(label)).map(|m| m.base)
        };
        let (Some(water), Some(twpa), Some(jitter)) = (
            get(machines, format!("CMP-0{b}"), "Cooling water out"),
            get(machines, format!("AMP-0{b}"), "TWPA gain"),
            get(machines, format!("CTL-0{b}"), "Pulse timing jitter"),
        ) else {
            continue;
        };
        let hot = (water - 23.0).max(0.0);
        let mc = {
            let dr = machines.iter_mut().find(|m| m.id == format!("DR-0{b}")).unwrap();
            dr.metric_mut("Mixing chamber").base = 9.6 + hot * 1.7;
            dr.metric_mut("4 K stage").base = 3.6 + hot * 0.08;
            9.6 + hot * 1.7
        };
        {
            let amp = machines.iter_mut().find(|m| m.id == format!("AMP-0{b}")).unwrap();
            amp.metric_mut("Readout SNR").base = 11.5 + (twpa - 20.4) * 1.1;
        }
        let warm = (mc - 10.0).max(0.0);
        let qpu = machines.iter_mut().find(|m| m.id == format!("QPU-B{b}")).unwrap();
        qpu.metric_mut("Median T1").base = 112.0 * (1.0 - warm / 22.0).clamp(0.25, 1.0);
        qpu.metric_mut("Two-qubit gate error").base = 0.55 + warm * 0.045 + (jitter - 5.0).max(0.0) * 0.05;
        qpu.metric_mut("Readout error").base = 1.4 + (19.8 - twpa).max(0.0) * 0.9;
    }
}

fn step_machines(machines: &mut [Machine], t: f64, rng: &mut Rng) {
    couple(machines);
    for m in machines.iter_mut() {
        for metric in &mut m.metrics {
            metric.step(t, rng);
        }
    }
}

// ---------------------------------------------------------------- QPU tests

pub const QUBITS: usize = 24;
pub const GRID_COLS: usize = 6;

pub const TEST_STAGES: [(&str, u32); 6] = [
    ("Room-temperature junction probe", 18),
    ("Cooldown to 10 mK", 40),
    ("Qubit spectroscopy", 22),
    ("Coherence (T1, T2)", 30),
    ("Gate benchmarking", 26),
    ("Readout calibration", 16),
];

/// Pass limits for a 24-qubit QPU.
pub mod spec {
    pub const MIN_WORKING_QUBITS: usize = 22;
    pub const MAX_JUNCTION_SPREAD_PCT: f64 = 3.0;
    pub const MIN_T1_US: f64 = 80.0;
    pub const MIN_T2_US: f64 = 60.0;
    pub const MIN_1Q_FIDELITY: f64 = 99.90;
    pub const MIN_2Q_FIDELITY: f64 = 99.00;
    pub const MIN_READOUT_FIDELITY: f64 = 97.0;
}

pub struct Qubit {
    pub working: bool,
    pub freq_ghz: f64,
    pub t1_us: f64,
    pub t2_us: f64,
    pub f1q: f64,
    pub readout: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Testing,
    Pass,
    Fail,
}

pub struct Qpu {
    pub serial: String,
    pub batch: &'static str,
    pub fridge: &'static str,
    pub qubits: Vec<Qubit>,
    pub junction_spread_pct: f64,
    pub f2q: f64,
    /// Index into TEST_STAGES of the stage running now (== len when done).
    pub stage: usize,
    pub stage_elapsed: u32,
    pub verdict: Verdict,
    pub finished_at: Option<String>,
}

pub struct Check {
    pub label: &'static str,
    pub value: String,
    pub limit: String,
    pub pass: bool,
    /// The test stage that produces this result.
    pub stage: usize,
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

impl Qpu {
    fn generate(serial: String, batch: &'static str, fridge: &'static str, quality: f64, rng: &mut Rng) -> Self {
        // quality ~ 1.0 is a good chip; lower values make a weaker one.
        let qubits = (0..QUBITS)
            .map(|i| {
                let working = rng.f64() > 0.035 / quality.powi(2);
                let t1 = (95.0 + 25.0 * rng.normal()) * quality;
                Qubit {
                    working,
                    freq_ghz: 4.6 + 0.12 * (i % 4) as f64 + 0.02 * rng.normal(),
                    t1_us: t1.max(8.0),
                    t2_us: (t1 * rng.range(0.6, 0.95)).max(5.0),
                    f1q: (99.95 - (1.0 - quality) * 0.25 + 0.02 * rng.normal()).min(99.995),
                    readout: (97.9 - (1.0 - quality) * 4.0 + 0.6 * rng.normal()).min(99.6),
                }
            })
            .collect();
        Self {
            serial,
            batch,
            fridge,
            qubits,
            junction_spread_pct: (1.8 + 0.6 * rng.normal()) / quality,
            f2q: (99.35 - (1.0 - quality) * 2.5 + 0.12 * rng.normal()).min(99.8),
            stage: 0,
            stage_elapsed: 0,
            verdict: Verdict::Testing,
            finished_at: None,
        }
    }

    // Deterministic sample measurements for the healthy demonstration batch.
    fn seed_healthy(&mut self) {
        for (i,q) in self.qubits.iter_mut().enumerate(){
            q.working=true;
            q.t1_us=98.+(i*17%35) as f64;
            q.t2_us=q.t1_us*0.78;
            q.f1q=99.94+(i%5) as f64*0.01;
            q.readout=98.+(i%8) as f64*0.1;
        }
        self.junction_spread_pct=1.6;
        self.f2q=99.5;
        if self.finished_at.is_some(){
            self.verdict=if self.checks().iter().all(|c|c.pass){Verdict::Pass}else{Verdict::Fail};
        }
    }

    fn finished(mut self, at: &str) -> Self {
        self.stage = TEST_STAGES.len();
        self.verdict = if self.checks().iter().all(|c| c.pass) { Verdict::Pass } else { Verdict::Fail };
        self.finished_at = Some(at.to_string());
        self
    }

    fn working(&self) -> impl Iterator<Item = &Qubit> {
        self.qubits.iter().filter(|q| q.working)
    }
    pub fn working_count(&self) -> usize {
        self.working().count()
    }
    pub fn median_t1(&self) -> f64 {
        median(self.working().map(|q| q.t1_us).collect())
    }
    pub fn median_t2(&self) -> f64 {
        median(self.working().map(|q| q.t2_us).collect())
    }
    pub fn median_f1q(&self) -> f64 {
        median(self.working().map(|q| q.f1q).collect())
    }
    pub fn median_readout(&self) -> f64 {
        median(self.working().map(|q| q.readout).collect())
    }
    /// Has the test stage `s` finished, so its results are known?
    pub fn done(&self, s: usize) -> bool {
        self.stage > s
    }
    pub fn progress(&self) -> f32 {
        let total: u32 = TEST_STAGES.iter().map(|s| s.1).sum();
        let elapsed: u32 = TEST_STAGES[..self.stage.min(TEST_STAGES.len())].iter().map(|s| s.1).sum::<u32>()
            + self.stage_elapsed;
        elapsed as f32 / total as f32
    }

    pub fn checks(&self) -> Vec<Check> {
        use spec::*;
        let w = self.working_count();
        vec![
            Check {
                label: "Junction resistance spread",
                value: format!("{:.1} %", self.junction_spread_pct),
                limit: format!("≤ {MAX_JUNCTION_SPREAD_PCT:.1} %"),
                pass: self.junction_spread_pct <= MAX_JUNCTION_SPREAD_PCT,
                stage: 0,
            },
            Check {
                label: "Working qubits",
                value: format!("{w} of {QUBITS}"),
                limit: format!("≥ {MIN_WORKING_QUBITS}"),
                pass: w >= MIN_WORKING_QUBITS,
                stage: 2,
            },
            Check {
                label: "Median T1",
                value: format!("{:.0} µs", self.median_t1()),
                limit: format!("≥ {MIN_T1_US:.0} µs"),
                pass: self.median_t1() >= MIN_T1_US,
                stage: 3,
            },
            Check {
                label: "Median T2 (echo)",
                value: format!("{:.0} µs", self.median_t2()),
                limit: format!("≥ {MIN_T2_US:.0} µs"),
                pass: self.median_t2() >= MIN_T2_US,
                stage: 3,
            },
            Check {
                label: "Single-qubit gate fidelity",
                value: format!("{:.3} %", self.median_f1q()),
                limit: format!("≥ {MIN_1Q_FIDELITY:.2} %"),
                pass: self.median_f1q() >= MIN_1Q_FIDELITY,
                stage: 4,
            },
            Check {
                label: "Two-qubit CZ fidelity",
                value: format!("{:.2} %", self.f2q),
                limit: format!("≥ {MIN_2Q_FIDELITY:.2} %"),
                pass: self.f2q >= MIN_2Q_FIDELITY,
                stage: 4,
            },
            Check {
                label: "Readout fidelity",
                value: format!("{:.1} %", self.median_readout()),
                limit: format!("≥ {MIN_READOUT_FIDELITY:.1} %"),
                pass: self.median_readout() >= MIN_READOUT_FIDELITY,
                stage: 5,
            },
        ]
    }

    /// One second of testing. Returns true when the unit has just finished.
    fn step(&mut self, now: &str) -> bool {
        if self.verdict != Verdict::Testing {
            return false;
        }
        self.stage_elapsed += 1;
        if self.stage_elapsed >= TEST_STAGES[self.stage].1 {
            self.stage += 1;
            self.stage_elapsed = 0;
            // A failed check ends the test early.
            let failed_now = self.checks().iter().any(|c| c.stage < self.stage && !c.pass);
            if failed_now || self.stage == TEST_STAGES.len() {
                self.verdict = if failed_now { Verdict::Fail } else { Verdict::Pass };
                self.finished_at = Some(now.to_string());
                return true;
            }
        }
        false
    }
}

// ---------------------------------------------------------------- production

pub struct Stage {
    pub name: &'static str,
    pub count: u32,
}

pub struct Production {
    pub target: u32,
    pub passed: u32,
    pub failed: u32,
    pub stages: Vec<Stage>,
}

// ---------------------------------------------------------------- simulator

pub struct Sim {
    rng: Rng,
    pub t: f64,
    pub materials: Vec<Material>,
    pub staff: Vec<StaffMember>,
    pub coverage: Vec<AreaCoverage>,
    pub machines: Vec<Machine>,
    pub qpus: Vec<Qpu>,
    pub production: Production,
    next_serial: u32,
    healthy_demo: bool,
}

impl Sim {
    // The fault-injection fixture is kept for the original regression tests.
    #[cfg(test)]
    pub fn new() -> Self { Self::build(false) }
    pub fn healthy() -> Self { Self::build(true) }
    fn build(healthy_demo:bool) -> Self {
        let mut rng = Rng::new(0x5EED_0F_0B17);
        let mut qpus = vec![
            Qpu::generate("QPU24-0412".into(), "B-1207", "DR-01", 1.0, &mut rng).finished("Yesterday 21:40"),
            Qpu::generate("QPU24-0413".into(), "B-1207", "DR-02", 0.80, &mut rng).finished("Yesterday 23:15"),
            Qpu::generate("QPU24-0414".into(), "B-1207", "DR-01", 1.05, &mut rng).finished("02:10"),
            Qpu::generate("QPU24-0415".into(), "B-1208", "DR-01", 1.02, &mut rng).finished("04:55"),
        ];
        let mut a = Qpu::generate("QPU24-0416".into(), "B-1208", "DR-01", 1.03, &mut rng);
        a.stage = 3;
        a.stage_elapsed = 12;
        let mut b = Qpu::generate("QPU24-0417".into(), "B-1208", "DR-02", 0.97, &mut rng);
        b.stage = 1;
        b.stage_elapsed = 20;
        qpus.push(a);
        qpus.push(b);

        let mut machines = machines();
        let mut inventory=materials();
        let mut team=staff();
        if healthy_demo {
            // Seed a steady shift without changing any detection or acceptance limits.
            for item in &mut inventory {
                if item.stock()!=Stock::Available {item.on_hand=item.reorder_at.max(item.needed)*2.;}
            }
            for person in &mut team {
                person.attendance=Attendance::Present;
                person.check_in=Some("05:55");
            }
            for m in &mut machines {
                m.maintenance=false;
                for x in &mut m.metrics {
                    x.drift=0.;
                    let span=x.hi-x.lo;
                    x.base=x.base.clamp(x.lo+0.25*span,x.hi-0.25*span);
                    x.noise=x.noise.min(0.004*span);
                }
            }
            for q in &mut qpus { q.seed_healthy(); }
        }
        // Pre-fill history so the charts have the last ten minutes on launch.
        let mut sim_t = -(HISTORY_SECS as f64);
        for _ in 0..HISTORY_SECS {
            step_machines(&mut machines, sim_t, &mut rng);
            sim_t += 1.0;
        }

        let passed = qpus.iter().filter(|q| q.verdict == Verdict::Pass).count() as u32;
        let failed = qpus.iter().filter(|q| q.verdict == Verdict::Fail).count() as u32;
        let production = Production {
            target: 8,
            passed,
            failed,
            stages: vec![
                Stage { name: "Wafer fab", count: 6 },
                Stage { name: "Dicing", count: 14 },
                Stage { name: "Packaging", count: 3 },
                Stage { name: "Cryo test", count: 2 },
            ],
        };

        Self {
            rng,
            t: 0.0,
            materials: inventory,
            staff: team,
            healthy_demo,
            coverage: coverage(),
            machines,
            qpus,
            production,
            next_serial: 418,
        }
    }

    /// Advance the plant by one second.
    pub fn step(&mut self) {
        self.t += 1.0;
        let t = self.t;
        step_machines(&mut self.machines, t, &mut self.rng);

        let now = chrono::Local::now().format("%H:%M").to_string();
        let mut freed_fridges = Vec::new();
        for q in &mut self.qpus {
            if q.step(&now) {
                match q.verdict {
                    Verdict::Pass => self.production.passed += 1,
                    _ => self.production.failed += 1,
                }
                freed_fridges.push(q.fridge);
                if let Some(m) = self.machines.iter_mut().find(|m| m.id == q.fridge) {
                    m.output_today += 1;
                }
            }
        }
        // Load the next packaged chip into each fridge that just freed up.
        for fridge in freed_fridges {
            let Some(packaging) = self.production.stages.iter_mut().find(|s| s.name == "Packaging") else {
                continue;
            };
            if packaging.count == 0 {
                continue; // nothing packaged and ready to test
            }
            packaging.count -= 1;
            let quality = self.rng.range(0.82, 1.08);
            let serial = format!("QPU24-{:04}", self.next_serial);
            self.next_serial += 1;
            let mut q = Qpu::generate(serial, "B-1208", fridge, quality, &mut self.rng);
            if self.healthy_demo {q.seed_healthy();}
            self.qpus.push(q);
        }
        if let Some(s) = self.production.stages.iter_mut().find(|s| s.name == "Cryo test") {
            s.count = self.qpus.iter().filter(|q| q.verdict == Verdict::Testing).count() as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_hour_of_plant_time_runs_and_dr02_fault_appears() {
        let mut sim = Sim::new();
        for _ in 0..3600 {
            sim.step();
        }
        let dr02 = sim.machines.iter().find(|m| m.id == "DR-02").unwrap();
        assert_eq!(dr02.state(), MachineState::Fault);
        let icp = sim.machines.iter().find(|m| m.id == "ICP-01").unwrap();
        assert_eq!(icp.state(), MachineState::Maintenance);
        // Tests keep finishing and new chips get loaded.
        let finished = sim.qpus.iter().filter(|q| q.verdict != Verdict::Testing).count();
        assert!(finished > 4, "only {finished} finished");
        assert_eq!(
            sim.production.passed + sim.production.failed,
            finished as u32
        );
        for m in &sim.machines {
            for metric in &m.metrics {
                assert_eq!(metric.history.len(), HISTORY_SECS);
            }
        }
    }

    #[test]
    fn stock_states() {
        let sim = Sim::new();
        let get = |n: &str| sim.materials.iter().find(|m| m.name == n).unwrap().stock();
        assert!(get("Tantalum sputter target") == Stock::Out);
        assert!(get("Indium bump-bond wire") == Stock::Short);
        assert!(get("Helium-3 mixture") == Stock::Low);
        assert!(get("Silicon wafers") == Stock::Available);
    }
}

#[cfg(test)]
mod timeline {
    use super::*;
    #[test]
    #[ignore]
    fn print_timeline() {
        let mut sim = Sim::new();
        for minute in [0, 2, 5, 10, 20, 40] {
            while sim.t < minute as f64 * 60.0 { sim.step(); }
            println!("--- minute {minute}");
            for m in &sim.machines {
                for x in &m.metrics {
                    if x.level() != Level::Good || x.minutes_to_limit().is_some() {
                        println!("{:8} {:24} {:>10} {:?} slope/min {:.3} eta {:?}", m.id, x.label, x.fmt(x.value), x.level(), x.slope_per_min(180), x.minutes_to_limit().map(|v| v.round()));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod startup {
    use super::*;
    #[test]
    fn healthy_shift_stays_quiet(){
        let mut sim=Sim::healthy();
        for i in 0..=3600 {
            let alerts=crate::findings::detect(&sim);
            assert!(alerts.is_empty(),"At {i}s: {alerts:?}");
            sim.step();
        }
        assert_eq!(sim.production.failed,0);
        assert_eq!(sim.machines.len(),20);
    }
}

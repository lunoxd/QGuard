//! Replay real-world datasets through QuantumGuard's detection and AI alerts.
//!
//! A dataset is loaded from Hugging Face (datasets-server API), a CSV link, a CSV
//! inside a zip, or a local file. Rows are played back in order. Each watched
//! reading gets a normal range learned from the first rows (padded percentiles). A reading
//! that stays outside its range, or a row the dataset itself labels as a failure,
//! raises an alert. Show a single in-app notice and analyze the first event.

use std::collections::VecDeque;
use std::io::Read as _;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

use crate::knowledge::FAILURE_MODES;
use crate::llm::{self, ChatMessage, LlmConfig};
use crate::theme::Level;

// ---------------------------------------------------------------- sources

#[derive(Clone, Debug)]
pub enum Source {
    LeedsExcerpt,
    Demo(crate::scenarios::Scenario),
    HuggingFace { dataset: String, config: String, split: String, filter: Option<String> },
    /// http(s) link or local path to a CSV, or to a zip holding the CSV.
    File { location: String, zip_member: Option<String> },
}

impl Source {
    pub fn describe(&self) -> String {
        match self {
            Source::LeedsExcerpt => "Vaughan et al. (2022), University of Leeds · doi:10.5518/1164 · CC BY 4.0".into(),
            Source::Demo(_) => "Synthetic training scenario".into(),
            Source::HuggingFace { dataset, split, filter, .. } => match filter {
                Some(f) => format!("huggingface.co/datasets/{dataset} ({split}, where {f})"),
                None => format!("huggingface.co/datasets/{dataset} ({split})"),
            },
            Source::File { location, zip_member: Some(m) } => format!("{location} → {m}"),
            Source::File { location, .. } => location.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    AtLeast,
    AtMost,
    Equals,
}

impl Op {
    pub const ALL: [Op; 3] = [Op::Equals, Op::AtLeast, Op::AtMost];
    pub fn symbol(self) -> &'static str {
        match self {
            Op::AtLeast => "≥",
            Op::AtMost => "≤",
            Op::Equals => "=",
        }
    }
    fn test(self, v: f64, target: f64) -> bool {
        match self {
            Op::AtLeast => v >= target,
            Op::AtMost => v <= target,
            Op::Equals => (v - target).abs() < 1e-9,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FailureRule {
    pub column: String,
    pub op: Op,
    pub value: f64,
    /// What a matching row means, e.g. "Air leak reported by the operator".
    pub label: String,
    /// Extra columns to show with the alert, e.g. failure sub-types.
    pub detail_columns: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    Scale(f64),
    /// Values below 0.01 are taken as seconds and turned into µs; larger ones are already µs.
    AutoMicros,
}

impl Transform {
    fn apply(self, v: f64) -> f64 {
        match self {
            Transform::Scale(k) => v * k,
            Transform::AutoMicros => {
                if v.abs() < 0.01 { v * 1e6 } else { v }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct WatchSpec {
    pub column: String,
    pub label: String,
    pub unit: String,
    pub transform: Transform,
}

impl WatchSpec {
    pub fn plain(column: &str) -> Self {
        Self { column: column.into(), label: column.into(), unit: String::new(), transform: Transform::Scale(1.0) }
    }
}

#[derive(Clone, Debug)]
pub struct XAxis {
    pub column: Option<String>,
    pub label: String,
    /// x = (value − first value) × scale; with no column, value is the row number.
    pub scale: f64,
}

/// Everything needed to fetch a dataset and replay it.
#[derive(Clone, Debug)]
pub struct Setup {
    pub title: String,
    pub component: String,
    pub expect: String,
    pub about: String,
    pub source: Source,
    pub max_rows: usize,
    /// Rows to skip before keeping any (after filtering).
    pub skip_rows: usize,
    pub row_filter: Option<(String, f64)>,
    /// Text column to sort rows by (e.g. a timestamp), Hugging Face sources only.
    pub sort_by: Option<String>,
    pub rename: Vec<(String, String)>,
    pub x: XAxis,
    pub watch: Vec<WatchSpec>,
    pub failure: Option<FailureRule>,
    /// Rows used to learn normal ranges; no alerts are raised during them.
    pub baseline_rows: usize,
}

pub fn presets() -> Vec<Setup> {
    let w = |column: &str, label: &str, unit: &str, k: f64| WatchSpec {
        column: column.into(),
        label: label.into(),
        unit: unit.into(),
        transform: Transform::Scale(k),
    };
    vec![
        Setup {
            title: "Cryostat heat rise · Leeds".into(),
            component: "Layer 4 · Cooling".into(),
            expect: "Recorded warming and recovery".into(),
            about: "University of Leeds experiment. Watch the mixing chamber warm above its initial baseline. The log does not establish a machine failure.".into(),
            source: Source::LeedsExcerpt,
            max_rows: 1200,
            skip_rows: 0,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: XAxis { column: Some("Time(secs)".into()), label: "hours".into(), scale: 1.0 / 3600.0 },
            watch: vec![w("MC RuO2 T(K)", "Mixing chamber", "mK", 1000.0), w("PT2 Plate T(K)", "4 K plate", "K", 1.0)],
            failure: None,
            baseline_rows: 250,
        },
        Setup {
            title: "IBM quantum processor: T1 drift on ibm_fez qubit 0".into(),
            component: "Quantum processing unit".into(),
            expect: "Healthy".into(),
            about: "Real calibration history from IBM's ibm_fez processor (phanerozoic/qiskit-calibration-drift): \
                    the T1 relaxation time of qubit 0 each time IBM re-measured it, with the geomagnetic Kp index \
                    at that moment. T1 drops are the qubit losing coherence; space weather and cosmic rays are one \
                    suspected cause. The dataset's own failure flag (is_failure_ceiling) raises an alert too."
                .into(),
            source: Source::HuggingFace {
                dataset: "phanerozoic/qiskit-calibration-drift".into(),
                config: "default".into(),
                split: "train".into(),
                filter: Some("\"backend\"='ibm_fez' AND \"property\"='T1' AND \"qubit_a\"=0".into()),
            },
            max_rows: 400,
            skip_rows: 0,
            row_filter: None,
            sort_by: Some("observed_time".into()),
            rename: vec![],
            x: XAxis { column: None, label: "measurement".into(), scale: 1.0 },
            watch: vec![
                WatchSpec {
                    column: "value".into(),
                    label: "T1, qubit 0".into(),
                    unit: "µs".into(),
                    transform: Transform::AutoMicros,
                },
                w("kp_index", "Geomagnetic Kp index", "", 1.0),
            ],
            failure: Some(FailureRule {
                column: "is_failure_ceiling".into(),
                op: Op::Equals,
                value: 1.0,
                label: "IBM flagged the calibration as at its failure ceiling".into(),
                detail_columns: vec![],
            }),
            baseline_rows: 60,
        },
        Setup {
            title: "Dilution refrigerator: Leeds DR-200 at base temperature".into(),
            component: "Dilution refrigerator".into(),
            expect: "Real warming episodes".into(),
            about: "Real log from an Oxford Instruments dilution refrigerator at the University of Leeds \
                    (doi 10.5518/1164, CC-BY 4.0), one reading every 30 s. The mixing chamber sits near 80 mK, \
                    then warms several times to about 90 mK while terahertz radiation is delivered into the \
                    cryostat during experiments."
                .into(),
            source: Source::File {
                location: "https://archive.researchdata.leeds.ac.uk/1034/3/Cryostat_Temperature_logs.zip".into(),
                zip_member: Some("Cryostat Temperature logs/log 210614 132824.csv".into()),
            },
            max_rows: 5000,
            skip_rows: 7700,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: XAxis { column: Some("Time(secs)".into()), label: "hours".into(), scale: 1.0 / 3600.0 },
            watch: vec![
                w("MC RuO2 T(K)", "Mixing chamber", "mK", 1000.0),
                w("Still T(K)", "Still", "K", 1.0),
                w("PT2 Plate T(K)", "4 K plate", "K", 1.0),
                w("P3 Still (mbar)", "Still pressure", "mbar", 1.0),
            ],
            failure: None,
            baseline_rows: 450,
        },
        Setup {
            title: "Compressor: MetroPT-3 air leak (Porto metro)".into(),
            component: "Cryogenic compressor".into(),
            expect: "Real failure".into(),
            about: "Real sensor data from the air compressor of a Porto metro train (MetroPT-3, CC-BY 4.0, \
                    via knoveleng/metropt-tsad), one reading every 10 s. It is not a cryogenic compressor, \
                    but it fails the same way: the operator reported an air leak, labelled in the data. \
                    Watch pressures, oil temperature and motor current before and during the leak."
                .into(),
            source: Source::File {
                location: "https://huggingface.co/datasets/knoveleng/metropt-tsad/resolve/main/MetroPT-TSB/001_MetroPT_id_1_air1-M3_tr_20000_1st_34328.csv".into(),
                zip_member: None,
            },
            max_rows: 15000,
            skip_rows: 28000,
            row_filter: None,
            sort_by: None,
            rename: [
                ("c0", "TP2"), ("c1", "TP3"), ("c2", "H1"), ("c3", "DV_pressure"), ("c4", "Reservoirs"),
                ("c5", "Oil_temperature"), ("c6", "Motor_current"), ("c7", "COMP"), ("c8", "DV_eletric"),
                ("c9", "Towers"), ("c10", "MPG"), ("c11", "LPS"), ("c12", "Pressure_switch"),
                ("c13", "Oil_level"), ("c14", "Caudal_impulses"),
            ]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
            x: XAxis { column: None, label: "hours".into(), scale: 10.0 / 3600.0 },
            watch: vec![
                w("TP2", "Compressor outlet pressure (TP2)", "bar", 1.0),
                w("Reservoirs", "Reservoir pressure", "bar", 1.0),
                w("Oil_temperature", "Oil temperature", "°C", 1.0),
                w("Motor_current", "Motor current", "A", 1.0),
            ],
            failure: Some(FailureRule {
                column: "Label".into(),
                op: Op::Equals,
                value: 1.0,
                label: "Air leak reported by the operator".into(),
                detail_columns: vec![],
            }),
            baseline_rows: 4000,
        },
        Setup {
            title: "Control electronics: cryogenic HEMT pulse generator".into(),
            component: "Control electronics".into(),
            expect: "Characterisation, no failures".into(),
            about: "Real measurements of qubit-control pulses made by a cryogenic HEMT signal generator \
                    (Zenodo 12514181, CC-BY 4.0): 1 kHz pulses recorded as the generator is taken through \
                    nine temperatures. There are no failures in it; use it to see how pulse voltage shifts \
                    with temperature against a range learned at the first temperature."
                .into(),
            source: Source::File {
                location: "https://zenodo.org/api/records/12514181/files/Temperature_database.csv/content".into(),
                zip_member: None,
            },
            max_rows: 5000,
            skip_rows: 0,
            row_filter: Some(("frequency".into(), 1000.0)),
            sort_by: None,
            rename: vec![],
            x: XAxis { column: None, label: "sample".into(), scale: 1.0 },
            watch: vec![w("voltage", "Pulse voltage", "V", 1.0), w("temperature", "Generator temperature", "K", 1.0)],
            failure: None,
            baseline_rows: 500,
        },
        Setup {
            title: "IBM quantum backends: ibm_fez, then ibm_marrakesh".into(),
            component: "Quantum processing unit".into(),
            expect: "Processor change".into(),
            about: "Real calibration averages recorded with 170 test circuits (sahilfarib/quantum-noise-transfer): \
                    mean T1, T2, readout error and two-qubit (CX) error. The first 85 circuits ran on ibm_fez and \
                    the rest on ibm_marrakesh, so the readings jump when the processor changes: a check that QuantumGuard \
                    notices a different machine behaving differently."
                .into(),
            source: Source::HuggingFace {
                dataset: "sahilfarib/quantum-noise-transfer".into(),
                config: "default".into(),
                split: "train".into(),
                filter: None,
            },
            max_rows: 200,
            skip_rows: 0,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: XAxis { column: None, label: "circuit".into(), scale: 1.0 },
            watch: vec![
                w("T1_mean", "Mean T1", "µs", 1e6),
                w("T2_mean", "Mean T2", "µs", 1e6),
                w("readout_error_mean", "Readout error", "%", 100.0),
                w("cx_error_mean", "Two-qubit (CX) error", "%", 100.0),
            ],
            failure: None,
            baseline_rows: 40,
        },
        Setup {
            title: "Milling machine: AI4I 2020 labelled failures".into(),
            component: "Fab equipment".into(),
            expect: "Labelled failures".into(),
            about: "AI4I 2020 predictive-maintenance benchmark (UCI, via TinchoARS on Hugging Face). Its authors \
                    generated it to mirror real machine data. Each row is a machining run; the labels mark \
                    tool-wear (TWF), heat-dissipation (HDF), power (PWF), overstrain (OSF) and random (RNF) failures."
                .into(),
            source: Source::HuggingFace {
                dataset: "TinchoARS/AI4I-2020-Predictive-Maintenance".into(),
                config: "default".into(),
                split: "train".into(),
                filter: None,
            },
            max_rows: 600,
            skip_rows: 0,
            row_filter: None,
            sort_by: None,
            rename: vec![],
            x: XAxis { column: Some("UDI".into()), label: "run".into(), scale: 1.0 },
            watch: vec![
                w("Process temperature [K]", "Process temperature", "K", 1.0),
                w("Rotational speed [rpm]", "Spindle speed", "rpm", 1.0),
                w("Torque [Nm]", "Torque", "N·m", 1.0),
                w("Tool wear [min]", "Tool wear", "min", 1.0),
            ],
            failure: Some(FailureRule {
                column: "Machine failure".into(),
                op: Op::Equals,
                value: 1.0,
                label: "Machine failure recorded".into(),
                detail_columns: ["TWF", "HDF", "PWF", "OSF", "RNF"].iter().map(|s| s.to_string()).collect(),
            }),
            baseline_rows: 100,
        },
    ]
}

// ---------------------------------------------------------------- loading

pub struct Column {
    pub name: String,
    pub values: Vec<f64>,
}

pub struct Dataset {
    pub columns: Vec<Column>,
    pub rows: usize,
}

impl Dataset {
    pub fn col(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name == name)
    }
    pub fn numeric_columns(&self) -> Vec<usize> {
        (0..self.columns.len())
            .filter(|&i| self.columns[i].values.iter().any(|v| v.is_finite()))
            .collect()
    }
}

/// Lenient number parsing: "1.2e-3", " 42 ", "300K", "true".
fn number(s: &str) -> f64 {
    let t = s.trim().trim_matches('\0').trim();
    if t.is_empty() {
        return f64::NAN;
    }
    if let Ok(v) = t.parse::<f64>() {
        return v;
    }
    match t.to_ascii_lowercase().as_str() {
        "true" => return 1.0,
        "false" => return 0.0,
        _ => {}
    }
    // A number followed by a unit, e.g. "300K".
    let end = t
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
        .last()
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    t[..end].parse().unwrap_or(f64::NAN)
}

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("QuantumGuard/0.1 (dataset replay)")
        .build()
        .map_err(|e| e.to_string())
}

type Progress = Arc<Mutex<String>>;

fn say(p: &Progress, s: impl Into<String>) {
    *p.lock().unwrap() = s.into();
}

/// Rows as (column name, text) tables, before conversion to numbers.
struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn load_hf(dataset: &str, config: &str, split: &str, filter: Option<&str>, max: usize, sort_by: Option<&str>, p: &Progress) -> Result<Table, String> {
    #[derive(Deserialize)]
    struct Feature {
        name: String,
    }
    #[derive(Deserialize)]
    struct RowWrap {
        row: serde_json::Map<String, serde_json::Value>,
    }
    #[derive(Deserialize)]
    struct Page {
        #[serde(default)]
        features: Vec<Feature>,
        #[serde(default)]
        rows: Vec<RowWrap>,
        #[serde(default)]
        num_rows_total: Option<usize>,
        #[serde(default)]
        error: Option<String>,
    }

    let client = http()?;
    let mut headers: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut offset = 0;
    let mut total = usize::MAX;
    while offset < max.min(total) {
        let endpoint = if filter.is_some() { "filter" } else { "rows" };
        let mut query = vec![
            ("dataset", dataset.to_string()),
            ("config", config.to_string()),
            ("split", split.to_string()),
            ("offset", offset.to_string()),
            ("length", 100.min(max - offset).to_string()),
        ];
        if let Some(f) = filter {
            query.push(("where", f.to_string()));
        }
        // Large datasets need the server to build an index first: retry while it does.
        let mut attempt = 0;
        let page = loop {
            attempt += 1;
            let resp = client
                .get(format!("https://datasets-server.huggingface.co/{endpoint}"))
                .query(&query)
                .send()
                .map_err(|e| format!("could not reach Hugging Face: {e}"))?;
            let page: Page = resp.json().map_err(|e| format!("unexpected reply from Hugging Face: {e}"))?;
            match &page.error {
                Some(e) if (e.contains("loading") || e.contains("not ready") || e.contains("busier")) && attempt < 20 => {
                    say(p, format!("Hugging Face is preparing the dataset ({e}). Retrying, attempt {attempt} of 20…"));
                    std::thread::sleep(Duration::from_secs(10));
                }
                Some(e) => return Err(format!("Hugging Face: {e}")),
                None => break page,
            }
        };
        if headers.is_empty() {
            headers = page.features.iter().map(|f| f.name.clone()).collect();
        }
        total = page.num_rows_total.unwrap_or(total);
        if page.rows.is_empty() {
            break;
        }
        for r in &page.rows {
            rows.push(
                headers
                    .iter()
                    .map(|h| match r.row.get(h) {
                        Some(serde_json::Value::String(s)) => s.clone(),
                        Some(serde_json::Value::Null) | None => String::new(),
                        Some(v) => v.to_string(),
                    })
                    .collect(),
            );
        }
        offset += page.rows.len();
        say(p, format!("Loaded {offset} of {} rows from Hugging Face…", max.min(total)));
    }
    if let Some(key) = sort_by.and_then(|k| headers.iter().position(|h| h == k)) {
        rows.sort_by(|a, b| a[key].cmp(&b[key]));
    }
    Ok(Table { headers, rows })
}

fn fetch_bytes(location: &str, p: &Progress) -> Result<Vec<u8>, String> {
    if location.starts_with("http://") || location.starts_with("https://") {
        say(p, format!("Downloading {location}…"));
        let resp = http()?.get(location).send().map_err(|e| format!("could not download: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("download failed: {}", resp.status()));
        }
        let mut buf = Vec::new();
        resp.take(400 * 1024 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| format!("download interrupted: {e}"))?;
        Ok(buf)
    } else {
        let path = shellexpand_home(location);
        std::fs::read(&path).map_err(|e| format!("could not read {path}: {e}"))
    }
}

fn shellexpand_home(s: &str) -> String {
    match (s.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(home)) => format!("{home}/{rest}"),
        _ => s.to_string(),
    }
}

fn load_file(location: &str, zip_member: Option<&str>, p: &Progress) -> Result<Table, String> {
    let bytes = fetch_bytes(location, p)?;
    let is_zip = bytes.starts_with(b"PK\x03\x04");
    let text_bytes = if is_zip {
        say(p, "Unpacking…");
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("bad zip: {e}"))?;
        let name = match zip_member {
            Some(m) => m.to_string(),
            None => (0..z.len())
                .filter_map(|i| z.by_index(i).ok().map(|f| f.name().to_string()))
                .find(|n| n.to_lowercase().ends_with(".csv"))
                .ok_or("the zip has no .csv file")?,
        };
        let mut f = z.by_name(&name).map_err(|_| format!("{name} is not in the zip"))?;
        let mut out = Vec::new();
        f.read_to_end(&mut out).map_err(|e| e.to_string())?;
        out
    } else {
        bytes
    };
    parse_csv(text_bytes,p)
}

fn parse_csv(text_bytes: Vec<u8>, p: &Progress) -> Result<Table,String> {
    say(p, "Reading rows…");
    // UTF-8, else Latin-1 (instrument logs); drop NUL padding, BOM and old Mac line endings.
    let text = match String::from_utf8(text_bytes) {
        Ok(s) => s,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    };
    let text: String = text.chars().filter(|&c| c != '\0' && c != '\u{feff}').collect();
    let text = text.replace("\r\n", "\n").replace('\r', "\n");

    let parse = |quoting: bool| -> Vec<Vec<String>> {
        csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .quoting(quoting)
            .from_reader(text.as_bytes())
            .records()
            .filter_map(|r| r.ok())
            .map(|r| r.iter().map(|s| s.trim().to_string()).collect())
            .collect()
    };
    // Header: the first line with 2+ fields, mostly not numbers, followed by a mostly-numeric line.
    // Widths may differ: some instrument logs name more columns than each row holds.
    let numeric_share = |r: &Vec<String>| r.iter().filter(|s| number(s).is_finite()).count() as f64 / r.len().max(1) as f64;
    let find_header = |records: &Vec<Vec<String>>| {
        (0..records.len().saturating_sub(1)).find(|&i| {
            // Judge the header only over the columns the data row actually has.
            let w = records[i].len().min(records[i + 1].len());
            w >= 2 && numeric_share(&records[i][..w].to_vec()) <= 0.5 && numeric_share(&records[i + 1]) > 0.5
        })
    };
    // Normal CSV first; instrument logs with stray quote bytes parse better without quoting.
    let mut records = parse(true);
    let mut header_at = find_header(&records);
    if header_at.is_none() {
        records = parse(false);
        header_at = find_header(&records);
    }
    let header_at = header_at.ok_or("could not find a header row followed by numeric data")?;
    let headers: Vec<String> = records[header_at]
        .iter()
        .enumerate()
        .map(|(i, h)| if h.is_empty() { format!("column {i}") } else { h.clone() })
        .collect();
    let rows = records.into_iter().skip(header_at + 1).filter(|r| r.len() >= 2).collect();
    Ok(Table { headers, rows })
}

pub fn load(setup: &Setup, p: &Progress) -> Result<Dataset, String> {
    let mut table = match &setup.source {
        Source::LeedsExcerpt => parse_csv(include_bytes!("../assets/leeds-warming.csv").to_vec(),p)?,
        Source::Demo(case) => return Ok(case.data()),
        Source::HuggingFace { dataset, config, split, filter } => load_hf(
            dataset,
            config,
            split,
            filter.as_deref(),
            setup.skip_rows + setup.max_rows,
            setup.sort_by.as_deref(),
            p,
        )?,
        Source::File { location, zip_member } => load_file(location, zip_member.as_deref(), p)?,
    };
    for (from, to) in &setup.rename {
        if let Some(h) = table.headers.iter_mut().find(|h| *h == from) {
            *h = to.clone();
        }
    }
    if let Some((col, v)) = &setup.row_filter {
        let i = table.headers.iter().position(|h| h == col).ok_or(format!("no column named {col}"))?;
        table.rows.retain(|r| r.get(i).is_some_and(|x| (number(x) - v).abs() < 1e-9));
    }
    let rows: Vec<_> = table.rows.into_iter().skip(setup.skip_rows).take(setup.max_rows).collect();
    if rows.is_empty() {
        return Err("the source returned no rows".into());
    }
    let columns = table
        .headers
        .iter()
        .enumerate()
        .map(|(i, name)| Column {
            name: name.clone(),
            values: rows.iter().map(|r| r.get(i).map_or(f64::NAN, |v| number(v))).collect(),
        })
        .collect();
    Ok(Dataset { columns, rows: rows.len() })
}

// ---------------------------------------------------------------- replay

pub struct Watch {
    pub col: usize,
    pub spec: WatchSpec,
    /// Normal range, in display units.
    pub lo: f64,
    pub hi: f64,
    streak: usize,
    calm: usize,
    open: bool,
}

impl Watch {
    pub fn value(&self, data: &Dataset, row: usize) -> f64 {
        self.spec.transform.apply(data.columns[self.col].values[row])
    }
    pub fn fmt(&self, v: f64) -> String {
        let a = v.abs();
        let d = if a >= 1000.0 { 0 } else if a >= 100.0 { 1 } else if a >= 1.0 { 2 } else { 4 };
        if self.spec.unit.is_empty() { format!("{v:.d$}") } else { format!("{v:.d$} {}", self.spec.unit) }
    }
}

#[derive(Clone)]
pub enum AiState {
    Waiting,
    Writing,
    Done {
        title: String,
        summary: String,
        actions: Vec<String>,
        /// The pattern the AI sees across the readings, e.g. which moved first.
        pattern: String,
        /// What the AI expects next if nothing changes; empty when it cannot tell.
        prediction: String,
        /// The model that wrote this analysis.
        model: String,
    },
    Failed(String),
    /// Not sent automatically (budget for this run used up).
    NotSent,
}

pub struct Alert {
    pub row: usize,
    pub x: f64,
    pub level: Level,
    /// What tripped, in plain words.
    pub trigger: String,
    /// Watch index, when a reading tripped it.
    pub watch: Option<usize>,
    /// Other readings that tripped during the same event.
    pub also: Vec<String>,
    pub ai: AiState,
}

/// Alerts the AI analyzes automatically per run; more can be asked for one by one.
pub const AUTO_AI_ALERTS: usize = 5;
/// Readings must stay out of range this many rows in a row before an alert.
pub const PERSIST_ROWS: usize = 3;
/// Readings that trip within this many rows of each other form one alert.
pub const EVENT_ROWS: usize = 20;

pub struct Replay {
    pub setup: Setup,
    pub data: Dataset,
    pub x: Vec<f64>,
    pub watches: Vec<Watch>,
    pub failure_col: Option<usize>,
    failure_open: bool,
    pub cursor: usize,
    pub playing: bool,
    /// Rows per second.
    pub speed: f32,
    acc: f32,
    pub alerts: Vec<Alert>,
    queue: VecDeque<usize>,
    pending: Option<(usize, Receiver<Result<AiState, String>>)>,
    pub ai_sent: usize,
    notice_shown: bool,
    notice_until: Option<f64>,
    /// Live AI forecasts made before any alert.
    pub forecast: crate::forecast::Forecaster,
}

impl Replay {
    pub fn new(setup: Setup, data: Dataset) -> Self {
        let x = match setup.x.column.as_deref().and_then(|c| data.col(c)) {
            Some(i) => {
                let v = &data.columns[i].values;
                let first = v.iter().copied().find(|x| x.is_finite()).unwrap_or(0.0);
                v.iter().map(|x| (x - first) * setup.x.scale).collect()
            }
            None => (0..data.rows).map(|i| i as f64 * setup.x.scale).collect(),
        };
        let failure_col = setup.failure.as_ref().and_then(|f| data.col(&f.column));
        let mut r = Self {
            setup,
            data,
            x,
            watches: Vec::new(),
            failure_col,
            failure_open: false,
            cursor: 0,
            playing: false,
            speed: 20.0,
            acc: 0.0,
            alerts: Vec::new(),
            queue: VecDeque::new(),
            pending: None,
            ai_sent: 0,
            notice_shown: false,
            notice_until: None,
            forecast: Default::default(),
        };
        for spec in r.setup.watch.clone() {
            r.add_watch(spec);
        }
        r
    }

    pub fn baseline_rows(&self) -> usize {
        self.setup.baseline_rows.clamp(5, self.data.rows.max(5) - 1).min(self.data.rows)
    }

    /// Watch a column, learning its normal range from the baseline rows.
    pub fn add_watch(&mut self, spec: WatchSpec) {
        let Some(col) = self.data.col(&spec.column) else { return };
        let n = self.baseline_rows();
        let vals: Vec<f64> = self.data.columns[col].values[..n]
            .iter()
            .map(|&v| spec.transform.apply(v))
            .filter(|v| v.is_finite())
            .collect();
        let (lo, hi) = if vals.is_empty() {
            (f64::NEG_INFINITY, f64::INFINITY)
        } else {
            // Percentiles, not mean ± kσ: many machine signals are on/off cycles, not bell curves.
            let mut v = vals;
            v.sort_by(|a, b| a.total_cmp(b));
            let q = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
            let (a, b) = (q(0.005), q(0.995));
            let median = q(0.5);
            // Widen by 25 % of the spread, and never narrower than ±2 % of the level.
            let pad = (0.25 * (b - a)).max(median.abs() * 0.02).max(1e-9);
            (a - pad, b + pad)
        };
        self.watches.push(Watch { col, spec, lo, hi, streak: 0, calm: 0, open: false });
    }

    pub fn remove_watch(&mut self, col: usize) {
        self.watches.retain(|w| w.col != col);
    }

    pub fn reset(&mut self) {
        self.cursor = 0;
        self.acc = 0.0;
        self.playing = false;
        self.alerts.clear();
        self.queue.clear();
        self.pending = None;
        self.ai_sent = 0;
        self.notice_shown=false;
        self.notice_until=None;
        self.forecast.clear();
        self.failure_open = false;
        for w in &mut self.watches {
            w.streak = 0;
            w.calm = 0;
            w.open = false;
        }
    }

    pub fn finished(&self) -> bool {
        self.cursor >= self.data.rows
    }

    /// Advance playback by `dt` seconds and run the AI alert queue.
    pub fn update(&mut self, dt: f32, ctx: &eframe::egui::Context) {
        self.poll_forecast();
        if self.playing && !self.forecast_holding() {
            self.acc += dt * self.speed;
            let mut steps = 0;
            while self.acc >= 1.0 && !self.finished() && steps < 5000 {
                if self.forecast_due() {
                    // Hold here until the AI has looked at the rows played so far.
                    self.start_forecast(ctx);
                    self.acc = 0.0;
                    break;
                }
                self.acc -= 1.0;
                self.process(self.cursor);
                self.cursor += 1;
                steps += 1;
            }
            if self.finished() {
                self.playing = false;
            }
        }
        self.run_ai(ctx);
    }

    /// Play every remaining row at once.
    pub fn run_to_end(&mut self) {
        while !self.finished() {
            self.process(self.cursor);
            self.cursor += 1;
        }
        self.playing = false;
    }

    fn raise(&mut self, row: usize, level: Level, trigger: String, watch: Option<usize>) {
        // Readings tripping within a few rows of an alert are the same event: fold them in.
        if watch.is_some() {
            if let Some(last) = self.alerts.last_mut().filter(|a| a.watch.is_some() && row - a.row <= EVENT_ROWS) {
                last.also.push(trigger);
                last.level = last.level.max(level);
                return;
            }
        }
        let id = self.alerts.len();
        let ai = if self.ai_sent < AUTO_AI_ALERTS {
            self.ai_sent += 1;
            self.queue.push_back(id);
            AiState::Waiting
        } else {
            AiState::NotSent
        };
        self.alerts.push(Alert { row, x: self.x[row], level, trigger, watch, also: Vec::new(), ai });
    }

    fn process(&mut self, row: usize) {
        let learning = row < self.baseline_rows();
        for wi in 0..self.watches.len() {
            let v = self.watches[wi].value(&self.data, row);
            if !v.is_finite() || learning {
                continue;
            }
            let w = &mut self.watches[wi];
            let out = v < w.lo || v > w.hi;
            if out {
                w.streak += 1;
                w.calm = 0;
            } else {
                w.calm += 1;
                w.streak = 0;
                if w.calm >= PERSIST_ROWS * 3 {
                    w.open = false;
                }
            }
            if out && w.streak == PERSIST_ROWS && !w.open {
                w.open = true;
                let span = w.hi - w.lo;
                let far = if v > w.hi { (v - w.hi) / span } else { (w.lo - v) / span };
                let level = if far > 0.5 { Level::Critical } else { Level::Warning };
                let side = if v > w.hi { "above" } else { "below" };
                let trigger = format!(
                    "{} is {}, {side} its learned normal range {} to {} for {PERSIST_ROWS} readings in a row",
                    w.spec.label,
                    w.fmt(v),
                    w.fmt(w.lo),
                    w.fmt(w.hi)
                );
                self.raise(row, level, trigger, Some(wi));
            }
        }
        if let (Some(fc), Some(rule)) = (self.failure_col, self.setup.failure.clone()) {
            let v = self.data.columns[fc].values[row];
            let hit = v.is_finite() && rule.op.test(v, rule.value);
            if hit && !self.failure_open {
                self.failure_open = true;
                let details: Vec<String> = rule
                    .detail_columns
                    .iter()
                    .filter_map(|c| self.data.col(c))
                    .filter(|&i| self.data.columns[i].values[row] >= 1.0)
                    .map(|i| self.data.columns[i].name.clone())
                    .collect();
                let extra = if details.is_empty() { String::new() } else { format!(" (types: {})", details.join(", ")) };
                let trigger = format!("{}: {} {} {}{extra}", rule.label, rule.column, rule.op.symbol(), rule.value);
                self.raise(row, Level::Critical, trigger, None);
            } else if !hit {
                self.failure_open = false;
            }
        }
    }

    /// Ask the AI to write an alert that was not sent automatically.
    pub fn ask_ai(&mut self, id: usize) {
        if let Some(a) = self.alerts.get_mut(id) {
            if matches!(a.ai, AiState::NotSent | AiState::Failed(_)) {
                a.ai = AiState::Waiting;
                self.queue.push_back(id);
            }
        }
    }

    fn run_ai(&mut self, ctx: &eframe::egui::Context) {
        if let Some((id, rx)) = &self.pending {
            if let Ok(result) = rx.try_recv() {
                let id = *id;
                self.pending = None;
                let state = result.unwrap_or_else(AiState::Failed);
                self.finish_alert(id, state);
            }
        }
        if self.pending.is_some() {
            return;
        }
        let Some(id) = self.queue.pop_front() else { return };
        let cfg = match LlmConfig::from_env() {
            Ok(c) => c,
            Err(e) => {
                self.finish_alert(id, AiState::Failed(e));
                return;
            }
        };
        self.alerts[id].ai = AiState::Writing;
        let messages = self.alert_prompt(id);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = llm::chat(&cfg, &messages, true).and_then(|t| parse_alert(&t)).map(|state| match state {
                AiState::Done { title, summary, actions, pattern, prediction, .. } => {
                    AiState::Done { title, summary, actions, pattern, prediction, model: cfg.model.clone() }
                }
                other => other,
            });
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.pending = Some((id, rx));
    }

    fn finish_alert(&mut self, id: usize, state: AiState) {
        self.alerts[id].ai=state;
    }

    // Popup timing is wall-clock time, independent of playback speed.
    pub fn notice_visible(&mut self, now:f64)->bool {
        if !self.notice_shown && (!self.alerts.is_empty() || self.forecast.first_flag().is_some()){
            self.notice_shown=true;
            self.notice_until=Some(now+9.);
        }
        self.notice_until.is_some_and(|until|now<until)
    }

    pub fn dismiss_notice(&mut self){self.notice_until=None;}

    pub fn recovered(&self)->bool {
        self.cursor>=9 && !self.alerts.is_empty() && !self.watches.is_empty() &&
        !self.failure_open && self.watches.iter().all(|w|w.calm>=9)
    }

    /// Straight-line estimate from the ten readings before `upto` of when the
    /// process-limit reading reaches its limit. Only the past is used.
    pub fn trend_estimate(&self, upto: usize) -> Option<String> {
        let rule = self.setup.failure.as_ref()?;
        let w = self.watches.iter().find(|w| w.spec.column == rule.column)?;
        if upto < 10 {
            return None;
        }
        let at = upto - 1;
        let now = w.value(&self.data, at);
        let span = self.x[at] - self.x[at - 9];
        let ahead = (rule.value - now) / ((now - w.value(&self.data, at - 9)) / span);
        // A flat reading gives a meaningless far-off date: only look ~20 windows ahead.
        (ahead.is_finite() && ahead > 0.0 && ahead <= 20.0 * span.abs()).then(|| {
            format!("{} reaches {} in about {:.0} {} at the current rate", w.spec.label, w.fmt(rule.value), ahead, self.setup.x.label)
        })
    }

    fn alert_prompt(&self, id: usize) -> Vec<ChatMessage> {
        use serde_json::json;
        let a = &self.alerts[id];
        let row = a.row;
        let readings: Vec<_> = self
            .watches
            .iter()
            .map(|w| {
                let from = row.saturating_sub(60);
                let recent: Vec<String> = (from..=row).step_by(3).map(|r| w.fmt(w.value(&self.data, r))).collect();
                json!({
                    "reading": w.spec.label,
                    "now": w.fmt(w.value(&self.data, row)),
                    "learned_normal_range": format!("{} to {}", w.fmt(w.lo), w.fmt(w.hi)),
                    "change_over_last_30_rows": w.fmt(w.value(&self.data, row) - w.value(&self.data, row.saturating_sub(30))),
                    "last_60_rows_every_3rd": recent,
                })
            })
            .collect();
        let earlier: Vec<_> = self.alerts[..id].iter().map(|e| format!("row {}: {}", e.row + 1, e.trigger)).collect();
        let limit = self.setup.failure.as_ref().map(|f| format!("{}: {} {} {}", f.label, f.column, f.op.symbol(), f.value));
        let estimate = self.trend_estimate(row + 1);
        let snapshot = json!({
            "dataset": self.setup.title,
            "component": self.setup.component,
            "about": self.setup.about,
            "source": self.setup.source.describe(),
            "row": format!("{} of {}", row + 1, self.data.rows),
            "position": format!("{:.2} {}", a.x, self.setup.x.label),
            "trigger": a.trigger,
            "also_tripped_in_same_event": a.also,
            "readings": readings,
            "earlier_alerts_this_run": earlier,
            "process_limit": limit,
            "straight_line_estimate": estimate,
        });
        let system = format!(
            r#"You write real-time alerts for QuantumGuard, which monitors quantum-computer hardware and production equipment.
A dataset is being replayed. Identify synthetic events as simulations. Use the source field to distinguish demo data from recordings. A monitoring rule just fired. Write the alert a technician sees.
Use only the facts given. Do not invent readings, causes or events. Say plainly when the cause cannot be told from the data.
Analyze the pattern in the recent readings: which reading moved first, whether others follow it, and whether the change is a steady drift, a step, a spike or noise.
Then predict what happens next if nothing is done. Early prediction is the point: if "about" says one reading drives another and the driving reading is drifting steadily, predict that the driven reading will follow toward the process limit, even if it has not moved yet, and say it is a forecast. "straight_line_estimate", when present, extrapolates the last ten readings; use it as a fact, but say if the pattern suggests it is too early or too late. Leave "prediction" empty when the data cannot support one.
Name the likely failure mode from this knowledge base when the evidence fits:
{FAILURE_MODES}
Reply with one JSON object:
{{"title": "plain title, under 7 words", "summary": "one sentence: what happened and the likely cause", "pattern": "one sentence: the pattern across readings", "prediction": "one sentence: what is likely next and roughly when, or empty", "actions": ["2–3 next steps, each under 12 words"]}}"#
        );
        vec![ChatMessage::system(system), ChatMessage::user(serde_json::to_string_pretty(&snapshot).unwrap())]
    }
}

fn parse_alert(text: &str) -> Result<AiState, String> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Raw {
        title: String,
        summary: String,
        explanation: String,
        failure_mode: String,
        pattern: String,
        prediction: String,
        actions: Vec<String>,
    }
    let body = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```");
    let r: Raw = serde_json::from_str(body).map_err(|e| format!("the AI reply was not valid JSON ({e})"))?;
    if r.title.is_empty() {
        return Err("the AI reply had no title".into());
    }
    Ok(AiState::Done { title: r.title, summary: r.summary, actions: r.actions, pattern: r.pattern, prediction: r.prediction, model: String::new() })
}

// ---------------------------------------------------------------- background loading

pub struct Loading {
    pub progress: Progress,
    rx: Receiver<Result<Dataset, String>>,
    setup: Setup,
}

impl Loading {
    pub fn start(setup: Setup, ctx: &eframe::egui::Context) -> Self {
        let progress: Progress = Arc::new(Mutex::new("Starting…".into()));
        let (tx, rx) = mpsc::channel();
        let (p, s, ctx) = (progress.clone(), setup.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = load(&s, &p);
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        Self { progress, rx, setup }
    }

    /// Ok(Some(replay)) when done, Err when it failed, Ok(None) while running.
    pub fn poll(&self) -> Result<Option<Replay>, String> {
        match self.rx.try_recv() {
            Ok(Ok(data)) => Ok(Some(Replay::new(self.setup.clone(), data))),
            Ok(Err(e)) => Err(e),
            Err(_) => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_numbers() {
        assert_eq!(number(" 42 "), 42.0);
        assert_eq!(number("300K"), 300.0);
        assert_eq!(number("1.61460675e+009"), 1.61460675e9);
        assert_eq!(number("true"), 1.0);
        assert!(number("ibm_fez").is_nan());
        assert_eq!(Transform::AutoMicros.apply(4.85e-5), 48.5);
        assert_eq!(Transform::AutoMicros.apply(53.5), 53.5);
    }

    /// Real AI alert on the MetroPT air leak: `cargo test live_alert -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_alert() {
        let _ = dotenvy::dotenv();
        let cfg = LlmConfig::from_env().expect("Rapid Router settings in .env");
        let setup = presets().into_iter().find(|p| p.title.contains("MetroPT")).unwrap();
        let p: Progress = Arc::new(Mutex::new(String::new()));
        let data = load(&setup, &p).unwrap();
        let mut r = Replay::new(setup, data);
        r.run_to_end();
        let id = r.alerts.iter().position(|a| a.watch.is_some()).unwrap_or(0);
        let t = std::time::Instant::now();
        let reply = llm::chat(&cfg, &r.alert_prompt(id), true).expect("chat");
        println!("trigger: {}\nreply in {:.1}s", r.alerts[id].trigger, t.elapsed().as_secs_f32());
        match parse_alert(&reply).expect("parse") {
            AiState::Done { title, summary, actions, pattern, prediction, .. } => {
                println!("TITLE: {title}\nSUMMARY: {summary}\nPATTERN: {pattern}\nPREDICTION: {prediction}\nSTEPS: {actions:?}");

            }
            _ => unreachable!(),
        }
    }

    /// Downloads every preset for real: `cargo test presets_load -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn presets_load_and_replay() {
        for setup in presets() {
            let p: Progress = Arc::new(Mutex::new(String::new()));
            let t = std::time::Instant::now();
            match load(&setup, &p) {
                Ok(data) => {
                    let mut r = Replay::new(setup.clone(), data);
                    let missing: Vec<_> = setup.watch.iter().filter(|w| r.data.col(&w.column).is_none()).map(|w| w.column.clone()).collect();
                    r.run_to_end();
                    println!(
                        "OK  {:55} rows {:5} watches {} missing {:?} alerts {} ({:.1}s)",
                        setup.title, r.data.rows, r.watches.len(), missing, r.alerts.len(), t.elapsed().as_secs_f32()
                    );
                    for w in &r.watches {
                        println!("      {:32} range {} to {}", w.spec.label, w.fmt(w.lo), w.fmt(w.hi));
                    }
                    for a in r.alerts.iter().take(6) {
                        println!("      row {:5} x {:8.2} {:?} {} (+{} more)", a.row, a.x, a.level, a.trigger, a.also.len());
                    }
                }
                Err(e) => println!("ERR {:55} {e}", setup.title),
            }
        }
    }
}


#[cfg(test)]
mod scenario_ai {
    use super::*;
    #[test]
    fn simulation_prompt_only_uses_observed_data() {
        let case=crate::scenarios::Scenario::Cooling;
        let mut r=Replay::new(case.setup(),case.data());
        r.run_to_end();
        let messages=r.alert_prompt(0);
        let body:serde_json::Value=serde_json::from_str(&messages[1].content).unwrap();
        assert_eq!(body["source"],"Synthetic training scenario");
        assert!(body["earlier_alerts_this_run"].as_array().unwrap().is_empty());
        assert!(body["trigger"].as_str().unwrap().contains("CMP-02"));
        assert_eq!(body["readings"][1]["now"],r.watches[1].fmt(r.watches[1].value(&r.data,r.alerts[0].row)));
    }

    #[test]
    #[ignore]
    fn live_scenario_explanation() {
        let _=dotenvy::dotenv();
        let cfg=LlmConfig::from_env().expect("Rapid Router settings");
        let case=crate::scenarios::Scenario::Cooling;
        let mut r=Replay::new(case.setup(),case.data());
        r.run_to_end();
        let reply=llm::chat(&cfg,&r.alert_prompt(0),true).expect("scenario AI");
        match parse_alert(&reply).unwrap() {
            AiState::Done{title,summary,actions,pattern,prediction,..}=> {
                assert!(!title.is_empty() && !summary.is_empty() && !actions.is_empty());
                println!("{title} · {summary}\npattern: {pattern}\nprediction: {prediction}");
            }
            _=>panic!("Expected an explanation"),
        }
    }
}

#[cfg(test)]
mod warming_test {
    use super::*;

    #[test]
    fn recorded_warming_and_recovery() {
        let setup = presets().into_iter().find(|p| matches!(p.source,Source::LeedsExcerpt)).unwrap();
        let data = load(&setup,&Arc::new(Mutex::new(String::new()))).unwrap();
        assert_eq!(data.rows,1200);
        let mut r = Replay::new(setup,data);
        r.run_to_end();
        let w=&r.watches[0];
        let peak=(0..r.cursor).map(|i|w.value(&r.data,i)).fold(f64::NEG_INFINITY,f64::max);
        println!("{} samples · baseline {:.2}–{:.2} mK · peak {:.2} mK · {} alerts",r.cursor,w.lo,w.hi,peak,r.alerts.len());
        for event in &r.alerts { println!("Sample {} · {}",event.row+1,event.trigger); }
        assert!(r.alerts.iter().any(|a|a.watch==Some(0)));
        assert!(r.alerts.iter().all(|a|a.row>=r.baseline_rows() && a.watch.is_some()));
        assert!((91.4..91.5).contains(&peak));
        assert!((r.cursor-30..r.cursor).all(|i|(w.lo..=w.hi).contains(&w.value(&r.data,i))));
    }
}

#[cfg(test)]
mod demo_checks {
    use super::*;
    use crate::scenarios::{self,Scenario};
    #[test]
    fn one_notice_and_analysis_per_run() {
        for case in scenarios::ALL {
            let mut r=Replay::new(case.setup(),case.data());
            for _ in 0..2 {
                let mut popups=0;
                let mut predicted=false;
                while !r.finished(){
                    r.process(r.cursor);
                    r.cursor+=1;
                    if r.notice_visible(r.cursor as f64){
                        popups+=1;
                        r.dismiss_notice();
                    }
                    if scenarios::prediction(&r).is_some() {
                        assert!(r.alerts.iter().all(|a|a.watch.is_some()));
                        predicted=true;
                    }
                }
                let fault=case!=Scenario::Healthy;
                assert_eq!(popups,usize::from(fault));
                assert_eq!(r.ai_sent,r.alerts.len().min(AUTO_AI_ALERTS));
                assert_eq!(predicted,fault);
                assert!(scenarios::passed(&r));
                r.reset();
            }
        }
    }

    #[test]
    fn notice_times_out_without_reopening(){
        let case=Scenario::Cooling;
        let mut r=Replay::new(case.setup(),case.data());
        r.run_to_end();
        assert!(r.notice_visible(3.));
        assert!(!r.notice_visible(12.));
        assert!(!r.notice_visible(50.));
    }
}

#[cfg(test)]
mod export {
    use super::*;

    /// Writes every dataset, as the app replays it, to `datasets/` in the project root:
    /// `cargo test export_datasets -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn export_datasets() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("datasets");
        std::fs::create_dir_all(&dir).unwrap();
        let setups: Vec<Setup> = crate::scenarios::ALL.into_iter().map(|s| s.setup()).chain(presets()).collect();
        let mut index = String::from(
            "# QuantumGuard datasets\n\nEach CSV holds exactly the rows and columns QuantumGuard replays for that scenario \
             (numeric values as the app reads them). Regenerate with `cargo test export_datasets -- --ignored`.\n\n\
             | File | Scenario | Area | Rows | Source |\n|---|---|---|---|---|\n",
        );
        for (n, setup) in setups.iter().enumerate() {
            let p: Progress = Arc::new(Mutex::new(String::new()));
            let slug: String = setup
                .title
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .split('-')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("-");
            let kind = if matches!(setup.source, Source::Demo(_)) { "synthetic" } else { "real" };
            let file = format!("{:02}-{kind}-{slug}.csv", n + 1);
            match load(setup, &p) {
                Ok(data) => {
                    let mut w = csv::Writer::from_path(dir.join(&file)).unwrap();
                    w.write_record(data.columns.iter().map(|c| c.name.as_str())).unwrap();
                    for row in 0..data.rows {
                        w.write_record(data.columns.iter().map(|c| {
                            let v = c.values[row];
                            if v.is_finite() { format!("{v}") } else { String::new() }
                        }))
                        .unwrap();
                    }
                    w.flush().unwrap();
                    let source = setup.source.describe().replace('|', "/").replace('\n', " ");
                    index.push_str(&format!("| `{file}` | {} | {} | {} | {source} |\n", setup.title, setup.component, data.rows));
                    println!("OK  {file} ({} rows)", data.rows);
                }
                Err(e) => println!("ERR {} {e}", setup.title),
            }
        }
        std::fs::write(dir.join("README.md"), index).unwrap();
    }
}

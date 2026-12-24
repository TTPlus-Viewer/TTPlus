//! Private numeric-only daily translator usage. Each viewer owns a session file,
//! so simultaneous viewers cannot overwrite each other's counters. All reading,
//! aggregation and atomic writes run through the background save queue.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Counts {
    pub incoming: u64,
    pub outgoing: u64,
    pub profiles: u64,
    pub checks: u64,
    pub errors: u64,
    pub input: u64,
    pub output: u64,
    pub thought: u64,
    pub cached: u64,
    #[serde(default)]
    pub models: [Meter; 2],
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Meter {
    pub calls: u64,
    checks: u64,
    input: u64,
    cached: u64,
    output: u64,
    check_units: u64,
}

// Hundredths of USD per million text tokens, standard rates on 2026-12-17.
// Input includes cached tokens. Output includes thinking.
const RATES: [(u64, u64, u64); 2] = [(30, 3, 250), (150, 15, 900)];
const EUR_UNIT: f64 = 1.0 / 100_000_000.0 / 1.0711;
impl Meter {
    fn units(&self, i: usize) -> u64 {
        let (input, cache, out) = RATES[i];
        self.input
            .saturating_sub(self.cached)
            .saturating_mul(input)
            .saturating_add(self.cached.saturating_mul(cache))
            .saturating_add(self.output.saturating_mul(out))
    }
    pub fn euros(&self, i: usize) -> f64 {
        self.units(i) as f64 * EUR_UNIT
    }
}
impl Counts {
    pub fn price(&mut self, model: &str) {
        let i = match model {
            "example-a" => 0,
            "example-b" => 1,
            _ => return,
        };
        if self.input == 0 || self.cached > self.input {
            return;
        }
        let m = &mut self.models[i];
        *m = Meter {
            calls: 1,
            checks: self.checks,
            input: self.input,
            cached: self.cached,
            output: self.output.saturating_add(self.thought),
            check_units: 0,
        };
        if self.checks > 0 {
            m.check_units = m.units(i);
        }
    }
    pub fn calls(&self) -> u64 {
        self.models[0].calls.saturating_add(self.models[1].calls)
    }
    pub fn partial(&self) -> bool {
        self.calls()
            < self
                .incoming
                .saturating_add(self.outgoing)
                .saturating_add(self.profiles)
                .saturating_add(self.checks)
    }
    pub fn cost(&self) -> f64 {
        self.models[0].euros(0) + self.models[1].euros(1)
    }
    pub fn mean(&self) -> Option<f64> {
        let mut n = 0.0;
        let mut cost = 0.0;
        for (i, m) in self.models.iter().enumerate() {
            n += m.calls.saturating_sub(m.checks) as f64;
            cost += m.units(i).saturating_sub(m.check_units) as f64 * EUR_UNIT;
        }
        (n > 0.0).then(|| cost / n)
    }
    pub fn saved(&self) -> f64 {
        self.models
            .iter()
            .zip(RATES)
            .map(|(m, (input, cache, _))| m.cached as f64 * (input - cache) as f64 * EUR_UNIT)
            .sum()
    }
    pub fn add(&mut self, other: &Self) {
        for (a, b) in self.models.iter_mut().zip(&other.models) {
            a.calls = a.calls.saturating_add(b.calls);
            a.checks = a.checks.saturating_add(b.checks);
            a.input = a.input.saturating_add(b.input);
            a.output = a.output.saturating_add(b.output);
            a.cached = a.cached.saturating_add(b.cached);
            a.check_units = a.check_units.saturating_add(b.check_units);
        }
        macro_rules! sum { ($($field:ident),*) => { $(self.$field = self.$field.saturating_add(other.$field);)* }; }
        sum!(incoming, outgoing, profiles, checks, errors, input, output, thought, cached);
    }
}

#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    pub session: Counts,
    pub rows: Arc<Vec<(String, Counts)>>,
    pub ready: bool,
    pub failed: bool,
}

impl Snapshot {
    pub fn period(&self, date: chrono::NaiveDate) -> (Counts, Counts, f64) {
        use chrono::Datelike;
        let day = date.to_string();
        let mut today = Counts::default();
        let mut month = Counts::default();
        for (key, row) in self.rows.iter() {
            if key.starts_with(&day[..7]) && key <= &day {
                month.add(row);
                if key == &day {
                    today.add(row);
                }
            }
        }
        let start = date.with_day(1).unwrap_or(date);
        let days = start
            .checked_add_months(chrono::Months::new(1))
            .map_or(31, |end| (end - start).num_days());
        let projection = month.cost() * days as f64 / f64::from(date.day());
        (today, month, projection)
    }
}
#[derive(Default)]
struct State {
    own: BTreeMap<String, Counts>,
    totals: BTreeMap<String, Counts>,
    view: Snapshot,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u8,
    days: BTreeMap<String, Counts>,
}

#[derive(Clone, Default)]
pub(crate) struct Store(Option<(PathBuf, Arc<Mutex<State>>)>);

fn prune(days: &mut BTreeMap<String, Counts>) {
    while days.len() > 366 {
        days.pop_first();
    }
}

fn decode(bytes: &[u8]) -> Option<File> {
    if bytes.len() > 256 * 1024 {
        return None;
    }
    let file: File = serde_json::from_slice(bytes).ok()?;
    if file.version != 1
        || file.days.len() > 366
        || file
            .days
            .keys()
            .any(|d| d.len() != 10 || chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err())
    {
        return None;
    }
    Some(file)
}

#[test]
fn translation_month_cost() {
    let mut c = Counts {
        incoming: 1,
        input: 1_000_000,
        cached: 500_000,
        output: 90,
        thought: 10,
        ..Default::default()
    };
    c.price("example-a");
    let mut check = Counts {
        checks: 1,
        input: 1_000_000,
        ..Default::default()
    };
    check.price("example-b");
    c.add(&check);
    assert!((c.mean().unwrap() * 1.0711 - 0.16525).abs() < 1e-9);
    assert!((c.saved() * 1.0711 - 0.135).abs() < 1e-9);
    let snap = Snapshot {
        rows: Arc::new(vec![("2024-02-01".into(), c.clone()), ("2024-01-31".into(), check)]),
        ..Default::default()
    };
    let (_, month, forecast) = snap.period("2024-02-01".parse().unwrap());
    assert_eq!(month, c);
    assert!((forecast * 1.0711 - 1.66525 * 29.0).abs() < 1e-9);
}
pub(crate) fn usage_folder() -> Option<PathBuf> {
    directories::ProjectDirs::from("org", "Aurora", "AuroraViewer").map(|dirs| dirs.data_local_dir().join("translator-usage"))
}

impl Store {
    pub(crate) fn new(enabled: bool) -> Self {
        if !enabled {
            return Self::default();
        }
        let Some(folder) = usage_folder() else {
            return Self::default();
        };
        Self::at(folder)
    }

    fn at(root: PathBuf) -> Self {
        let path = root.join(format!("session-{}.json", uuid::Uuid::new_v4()));
        let state = Arc::new(Mutex::new(State::default()));
        let loaded = state.clone();
        crate::saves::change(path.clone(), move || {
            let (totals, failed) = load(&root);
            let mut state = loaded.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            state.totals = totals;
            state.view = Snapshot {
                session: state.view.session.clone(),
                rows: Arc::new(state.totals.iter().rev().map(|(d, c)| (d.clone(), c.clone())).collect()),
                ready: true,
                failed,
            };
        });
        Self(Some((path, state)))
    }

    pub(crate) fn snapshot(&self) -> Option<Snapshot> {
        self.0.as_ref()?.1.try_lock().ok().map(|s| s.view.clone())
    }

    pub(crate) fn record(&self, counts: Counts) {
        self.record_on(chrono::Local::now().format("%Y-%m-%d").to_string(), counts);
    }

    fn record_on(&self, date: String, counts: Counts) {
        let Some((path, state)) = &self.0 else { return };
        let path = path.clone();
        let state = state.clone();
        crate::saves::change(path.clone(), move || {
            let days = {
                let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                s.view.session.add(&counts);
                s.own.entry(date.clone()).or_default().add(&counts);
                s.totals.entry(date).or_default().add(&counts);
                prune(&mut s.own);
                prune(&mut s.totals);
                s.view.rows = Arc::new(s.totals.iter().rev().map(|(d, c)| (d.clone(), c.clone())).collect());
                s.own.clone()
            };
            let saved = (|| -> Result<(), Box<dyn std::error::Error>> {
                std::fs::create_dir_all(path.parent().ok_or("usage directory missing")?)?;
                let bytes = serde_json::to_vec(&File { version: 1, days })?;
                crate::atomic_file::write(&path, &bytes)?;
                Ok(())
            })();
            if saved.is_err() {
                log::warn!("translator numeric usage history could not be saved");
                state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).view.failed = true;
            }
        });
    }
}

fn load(root: &Path) -> (BTreeMap<String, Counts>, bool) {
    let mut totals: BTreeMap<String, Counts> = BTreeMap::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (totals, false),
        Err(_) => return (totals, true),
    };
    let mut failed = false;
    for entry in entries {
        let Ok(entry) = entry else {
            failed = true;
            continue;
        };
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("session-") || !name.ends_with(".json") {
            continue;
        }
        let file = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= 256 * 1024)
            .and_then(|_| std::fs::read(&path).ok())
            .and_then(|bytes| decode(&bytes));
        let Some(file) = file else {
            failed = true;
            continue;
        };
        for (day, counts) in file.days {
            totals.entry(day).or_default().add(&counts);
        }
        prune(&mut totals);
    }
    (totals, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_usage_survives_restart_and_merges_sessions_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("aurora-numeric-usage-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temporary usage directory");
        let a = Store::at(dir.clone());
        let b = Store::at(dir.clone());
        a.record_on(
            "2026-12-15".into(),
            Counts {
                outgoing: 2,
                input: 20,
                ..Default::default()
            },
        );
        b.record_on(
            "2026-12-15".into(),
            Counts {
                incoming: 3,
                errors: 1,
                ..Default::default()
            },
        );
        a.record_on(
            "2026-12-16".into(),
            Counts {
                checks: 1,
                ..Default::default()
            },
        );
        for store in [&a, &b] {
            assert!(crate::saves::wait_for(
                &store.0.as_ref().expect("store").0,
                std::time::Duration::from_secs(5)
            ));
        }
        let (days, failed) = load(&dir);
        assert!(!failed);
        assert_eq!(days["2026-12-15"].outgoing, 2);
        assert_eq!(days["2026-12-15"].incoming, 3);
        assert_eq!(days["2026-12-15"].input, 20);
        assert_eq!(days["2026-12-16"].checks, 1);
        let reopened = Store::at(dir.clone());
        assert!(crate::saves::wait_for(
            &reopened.0.as_ref().expect("store").0,
            std::time::Duration::from_secs(5)
        ));
        assert_eq!(reopened.snapshot().expect("snapshot").rows.len(), 2);
        std::fs::remove_dir_all(dir).expect("remove this test's unique directory");
    }

    #[test]
    fn usage_schema_rejects_text_unknown_fields_bad_dates_and_versions() {
        for bytes in [
            br#"{"version":2,"days":{}}"#.as_slice(),
            br#"{"version":1,"days":{},"message":"private"}"#,
            br#"{"version":1,"days":{"invalid":{}}}"#,
            b"not json",
        ] {
            assert!(decode(bytes).is_none());
        }
        let mut a = Counts {
            input: u64::MAX,
            ..Default::default()
        };
        a.add(&Counts {
            input: 5,
            ..Default::default()
        });
        assert_eq!(a.input, u64::MAX);
        let store = Store::new(false);
        store.record(Counts::default());
        assert!(store.snapshot().is_none());
    }
}

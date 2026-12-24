// Original copyright notices of the code referenced for comparison only:
// llrecentpeople.cpp, Copyright (C) 2010, Linden Research, Inc. (LGPL-2.1-only).
// TT+ implements its local encounter journal independently.
//! Private per-account encounter journal. Unlike LLRecentPeople::add
//! (indra/newview/llrecentpeople.cpp), opening an IM or receiving a remote
//! message is never evidence that two residents met in person.
use super::{World, radar::Sighting};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

const LIMIT: usize = 10_000;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const DWELL: Duration = Duration::from_secs(60);
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Off,
    Nearby,
    Direct,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Place {
    pub region: String,
    pub parcel: String,
    pub(crate) local: i32,
}
impl Place {
    pub fn label(&self) -> String {
        if self.parcel.is_empty() || self.region == self.parcel {
            self.region.clone()
        } else {
            format!("{} · {}", self.parcel, self.region)
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Person(Uuid),
    Place(Place),
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Visit {
    pub id: Uuid,
    pub name: String,
    pub place: Place,
    pub time: i64,
}
impl Visit {
    pub fn matches(&self, key: &Key) -> bool {
        match key {
            Key::Person(id) => self.id == *id,
            Key::Place(place) => self.place == *place,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    mode: Mode,
    days: u16,
    excluded: Vec<Place>,
    visits: Vec<Visit>,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            days: 90,
            excluded: Vec::new(),
            visits: Vec::new(),
        }
    }
}
struct Stay {
    since: Instant,
    recorded: bool,
}
#[derive(Default)]
pub struct History {
    data: Saved,
    path: Option<PathBuf>,
    loading: Option<crossbeam_channel::Receiver<Option<Saved>>>,
    failed: Arc<AtomicBool>,
    active: HashMap<Uuid, Stay>,
    here: Option<Place>,
    last: Option<Instant>,
    counts: HashMap<Uuid, (usize, i64)>,
    pub revision: u64,
}
pub enum Change {
    Mode(Mode),
    Days(u16),
    Forget(Option<Key>),
    Exclude(Place, bool),
}
impl History {
    pub fn open(root: PathBuf, grid: &str) -> Self {
        if grid.is_empty() || grid.starts_with("demo") {
            return Self::default();
        }
        let path = root.join("social").join(grid).join("encounters-v1.json");
        let (tx, rx) = crossbeam_channel::bounded(1);
        let source = path.clone();
        crate::saves::in_turn(path.clone(), move || {
            let result = match std::fs::metadata(&source) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Saved::default()),
                Ok(m) if m.len() <= MAX_BYTES => std::fs::read(source)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
                    .filter(|s| s.visits.len() <= LIMIT && matches!(s.days, 0 | 30 | 90 | 180)),
                _ => None,
            };
            let _ = tx.send(result);
        });
        Self {
            path: Some(path),
            loading: Some(rx),
            ..Default::default()
        }
    }
    pub fn busy(&self) -> bool {
        self.loading.is_some()
    }
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
    pub fn mode(&self) -> Mode {
        self.data.mode
    }
    pub fn days(&self) -> u16 {
        self.data.days
    }
    pub fn visits(&self) -> &[Visit] {
        &self.data.visits
    }
    pub fn excluded(&self) -> &[Place] {
        &self.data.excluded
    }
    pub fn stats(&self, id: &Uuid) -> Option<(usize, i64)> {
        self.counts.get(id).copied()
    }
    fn reindex(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.counts.clear();
        for v in &self.data.visits {
            let s = self.counts.entry(v.id).or_insert((0, v.time));
            s.0 += 1;
            s.1 = s.1.max(v.time);
        }
    }
    fn save(&mut self) {
        self.reindex();
        let Some(path) = self.path.clone() else { return };
        let snapshot = self.data.clone();
        let failed = self.failed.clone();
        crate::saves::replace(path.clone(), move || {
            let result = serde_json::to_vec(&snapshot).map_err(std::io::Error::other).and_then(|bytes| {
                if bytes.len() as u64 > MAX_BYTES {
                    return Err(std::io::Error::other("encounter file size"));
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                crate::atomic_file::write(&path, &bytes)
            });
            failed.store(result.is_err(), Ordering::Relaxed);
            if result.is_err() {
                log::warn!("Could not save encounter history");
            }
        });
    }
    fn expire(&mut self, now: i64) -> bool {
        if self.data.days == 0 {
            return false;
        }
        let old = self.data.visits.len();
        let cutoff = now - i64::from(self.data.days) * 86400;
        self.data.visits.retain(|v| v.time >= cutoff);
        old != self.data.visits.len()
    }
    fn poll(&mut self, now: i64) {
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Some(data)) => {
                    self.data = data;
                    self.reindex();
                }
                Err(crossbeam_channel::TryRecvError::Empty) => return,
                _ => {
                    self.path = None;
                    self.failed.store(true, Ordering::Relaxed);
                    log::warn!("Could not load encounter history");
                }
            }
            self.loading = None;
        }
        if self.expire(now) {
            self.save();
        }
    }
    pub fn change(&mut self, change: Change) {
        if self.busy() || (self.failed() && self.path.is_none()) {
            return;
        }
        match change {
            Change::Mode(mode) => {
                self.data.mode = mode;
                self.reset();
            }
            Change::Days(days) if matches!(days, 0 | 30 | 90 | 180) => {
                self.data.days = days;
                self.expire(chrono::Utc::now().timestamp());
            }
            Change::Days(_) => return,
            Change::Forget(key) => self.data.visits.retain(|v| key.as_ref().is_some_and(|k| !v.matches(k))),
            Change::Exclude(place, on) => {
                self.data.excluded.retain(|p| p != &place);
                if on {
                    self.data.excluded.push(place);
                }
                self.reset();
            }
        }
        self.save();
    }
    fn reset(&mut self) {
        self.active.clear();
        self.here = None;
        self.last = None;
    }
    fn start(&mut self, place: Place, at: Instant) -> bool {
        if self.data.excluded.contains(&place) {
            self.reset();
            return false;
        }
        if self.here.as_ref() != Some(&place)
            || self
                .last
                .is_some_and(|last| at.saturating_duration_since(last) > Duration::from_secs(5))
        {
            self.active.clear();
            self.here = Some(place);
        }
        self.last = Some(at);
        true
    }
    fn observe(&mut self, id: Uuid, at: Instant, direct: bool) -> bool {
        let stay = self.active.entry(id).or_insert(Stay {
            since: at,
            recorded: false,
        });
        if stay.recorded
            || !(direct && self.data.mode == Mode::Direct
                || self.data.mode == Mode::Nearby && at.saturating_duration_since(stay.since) >= DWELL)
        {
            return false;
        }
        stay.recorded = true;
        true
    }
    fn append(&mut self, visits: Vec<Visit>) {
        if visits.is_empty() {
            return;
        }
        self.data.visits.extend(visits);
        let excess = self.data.visits.len().saturating_sub(LIMIT);
        self.data.visits.drain(..excess);
        self.save();
    }
}

impl World {
    pub fn demo_encounters(&mut self) -> Option<Uuid> {
        if self.encounters.path.is_some() {
            return None;
        }
        let mut visits = Vec::new();
        for (i, s) in super::radar::sightings(self)
            .into_iter()
            .filter(|s| s.loaded && s.id != self.agent_id)
            .take(12)
            .enumerate()
        {
            for j in [1, 2, 1] {
                let place = Place {
                    region: "Demo".into(),
                    parcel: format!("Demo {j}"),
                    local: j,
                };
                visits.push(self.visit(
                    s.id,
                    place,
                    chrono::Utc::now().timestamp() - i as i64 * 3600 - visits.len() as i64 * 60,
                ));
            }
        }
        let id = visits.first()?.id;
        visits.reverse();
        self.encounters.append(visits);
        Some(id)
    }
    pub fn encounters_allowed(&self) -> bool {
        !["showloc", "shownames", "shownearby", "shownametags"]
            .iter()
            .any(|rule| self.rlva.has(rule))
    }
    pub fn encounter_place(&self) -> Option<Place> {
        if self.teleporting || !self.encounters_allowed() {
            return None;
        }
        let region = self.main()?.name.trim();
        if region.is_empty() {
            return None;
        }
        let parcel = self.parcel.as_ref()?;
        Some(Place {
            region: region.chars().take(128).collect(),
            parcel: parcel.name.trim().chars().take(128).collect(),
            local: parcel.local_id,
        })
    }
    fn encounter_eligible(&self, id: Uuid) -> bool {
        !id.is_nil() && id != self.agent_id && !self.is_avatar_blocked(&id) && self.rlva_can_name(id) && !self.is_local_copy(&id)
    }
    fn visit(&self, id: Uuid, place: Place, time: i64) -> Visit {
        Visit {
            id,
            name: self.social.name_in(super::names::NameScope::World, &id).chars().take(128).collect(),
            place,
            time,
        }
    }
    pub fn survey_encounters(&mut self, seen: &[Sighting], at: Instant) {
        let now = chrono::Utc::now().timestamp();
        self.encounters.poll(now);
        if self.encounters.mode() == Mode::Off {
            return;
        }
        let Some(place) = self.encounter_place() else {
            self.encounters.reset();
            return;
        };
        if !self.encounters.start(place.clone(), at) {
            return;
        }
        let nearby: HashSet<_> = seen
            .iter()
            .filter(|s| {
                s.loaded
                    && Some(s.region) == self.main_region
                    && s.position.distance_squared(self.agent.position) <= 900.0
                    && self.encounter_eligible(s.id)
            })
            .map(|s| s.id)
            .collect();
        self.encounters.active.retain(|id, _| nearby.contains(id));
        if self.encounters.mode() == Mode::Nearby {
            let mut visits = Vec::new();
            for id in nearby {
                if self.encounters.observe(id, at, false) {
                    visits.push(self.visit(id, place.clone(), now));
                }
            }
            self.encounters.append(visits);
        }
    }
    pub(super) fn direct_encounter(&mut self, id: Uuid) {
        if self.encounters.mode() != Mode::Direct || !self.encounter_eligible(id) {
            return;
        }
        let Some(place) = self.encounter_place() else { return };
        let Some(o) = self.objects.index_of_uuid(&id).and_then(|i| self.objects.get(i)) else {
            return;
        };
        if !o.is_avatar()
            || Some(o.key.region) != self.main_region
            || !super::radar::native_position(self, o).is_some_and(|p| p.distance_squared(self.agent.position) <= 900.0)
        {
            return;
        }
        let at = Instant::now();
        if self.encounters.start(place.clone(), at) && self.encounters.observe(id, at, true) {
            let visit = self.visit(id, place, chrono::Utc::now().timestamp());
            self.encounters.append(vec![visit]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn place(local: i32) -> Place {
        Place {
            region: "Demo".into(),
            parcel: local.to_string(),
            local,
        }
    }
    fn visit(n: u128, local: i32, time: i64) -> Visit {
        Visit {
            id: Uuid::from_u128(n),
            name: n.to_string(),
            place: place(local),
            time,
        }
    }
    #[test]
    fn continuous_stay_and_modes() {
        let mut h = History::default();
        let t = Instant::now();
        let id = Uuid::from_u128(1);
        assert_eq!(h.mode(), Mode::Off);
        assert!(!h.observe(id, t, true));
        h.change(Change::Mode(Mode::Nearby));
        for i in 0..=65 {
            let at = t + Duration::from_secs(i);
            assert!(h.start(place(1), at));
            assert_eq!(h.observe(id, at, false), i == 60);
        }
        assert!(h.start(place(2), t + Duration::from_secs(66)));
        assert!(!h.observe(id, t + Duration::from_secs(66), false));
        assert!(h.start(place(2), t + Duration::from_secs(150)));
        assert!(!h.observe(id, t + Duration::from_secs(150), false));
        h.change(Change::Mode(Mode::Direct));
        assert!(!h.observe(id, t, false));
        assert!(!h.observe(id, t + DWELL, false));
        assert!(h.observe(id, t + DWELL, true));
        assert!(!h.observe(id, t + DWELL, true));
        h.change(Change::Exclude(place(1), true));
        assert!(!h.start(place(1), t));
        assert!(h.start(place(2), t));
    }
    #[test]
    fn retention_and_removal() {
        let mut h = History::default();
        let now = chrono::Utc::now().timestamp();
        h.append(vec![
            visit(1, 1, now),
            visit(1, 2, now - 32 * 86400),
            visit(2, 1, now),
            visit(3, 3, now),
        ]);
        let id = Uuid::from_u128(1);
        assert_eq!(h.stats(&id), Some((2, now)));
        h.change(Change::Days(0));
        assert_eq!(h.visits().len(), 4);
        h.change(Change::Days(30));
        assert_eq!(h.stats(&id), Some((1, now)));
        h.change(Change::Forget(Some(Key::Person(id))));
        assert_eq!(h.stats(&id), None);
        assert_eq!(h.visits().len(), 2);
        h.change(Change::Forget(Some(Key::Place(place(1)))));
        assert_eq!(h.visits().len(), 1);
        h.change(Change::Forget(None));
        assert!(h.visits().is_empty());
    }
    #[test]
    fn storage_is_scoped_and_unreadable_data_survives() {
        let root = std::env::temp_dir().join(format!("aurora-encounters-{}", Uuid::new_v4()));
        let now = chrono::Utc::now().timestamp();
        let read = |grid: &str| {
            let mut h = History::open(root.clone(), grid);
            assert!(crate::saves::wait_for(h.path.as_ref().unwrap(), Duration::from_secs(10)));
            h.poll(now);
            assert!(!h.busy());
            h
        };
        let mut h = read("a");
        h.change(Change::Mode(Mode::Direct));
        h.append(vec![visit(1, 1, now)]);
        let path = h.path.unwrap();
        assert!(crate::saves::wait_for(&path, Duration::from_secs(10)));
        assert_eq!(read("a").visits().len(), 1);
        assert_eq!(read("b").mode(), Mode::Off);
        std::fs::write(&path, b"{").unwrap();
        let mut bad = read("a");
        assert!(bad.failed());
        bad.change(Change::Forget(None));
        assert_eq!(std::fs::read(path).unwrap(), b"{");
        std::fs::remove_dir_all(root).unwrap();
    }
}

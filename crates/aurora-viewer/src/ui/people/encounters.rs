//! Two views of the same local journal. A click switches the grouping and
//! restricts it to the person or place that was clicked.
use super::{PeopleAction, rows};
use crate::{
    theme::Palette,
    ui::widgets,
    world::{
        World,
        encounters::{Change, Key, Mode, Visit},
    },
};
use aurora_i18n::tr;
use egui::{RichText, Vec2};
use std::collections::HashMap;
use uuid::Uuid;

struct Group {
    key: Key,
    label: String,
    first: i64,
    last: i64,
    count: usize,
}
fn group<'a>(visits: impl Iterator<Item = &'a Visit>, places: bool, focus: Option<&Key>) -> Vec<Group> {
    let mut groups = HashMap::new();
    for visit in visits {
        if focus.is_some_and(|k| !visit.matches(k)) {
            continue;
        }
        let key = if places {
            Key::Place(visit.place.clone())
        } else {
            Key::Person(visit.id)
        };
        let line = groups.entry(key.clone()).or_insert_with(|| Group {
            key,
            label: if places { visit.place.label() } else { visit.name.clone() },
            first: visit.time,
            last: visit.time,
            count: 0,
        });
        line.count += 1;
        line.first = line.first.min(visit.time);
        if visit.time >= line.last {
            line.last = visit.time;
            if !places {
                line.label.clone_from(&visit.name);
            }
        }
    }
    let mut list: Vec<_> = groups.into_values().collect();
    list.sort_unstable_by(|a, b| b.last.cmp(&a.last).then_with(|| a.label.cmp(&b.label)));
    list
}
pub(crate) fn day(d: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let month = crate::ui::land::months()[d.month0() as usize];
    match aurora_i18n::language() {
        "ja" | "zh-Hant" | "zh-Hans" => d.format("%Y年%m月%d日").to_string(),
        "en" | "en-US" => format!("{month} {}, {}", d.day(), d.year()),
        "it" => format!("{} {} {}", d.day(), month.to_lowercase(), d.year()),
        _ => format!("{} {month} {}", d.day(), d.year()),
    }
}
fn date(time: i64) -> String {
    chrono::DateTime::from_timestamp(time, 0)
        .map(|t| {
            let local = t.with_timezone(&chrono::Local);
            format!("{} · {}", day(local.date_naive()), local.format("%H:%M"))
        })
        .unwrap_or_default()
}
fn relative(time: i64, now: chrono::DateTime<chrono::Local>) -> String {
    let Some(t) = chrono::DateTime::from_timestamp(time, 0) else {
        return String::new();
    };
    let local = t.with_timezone(&chrono::Local);
    let elapsed = now.timestamp().saturating_sub(time);
    let clock = local.format("%H:%M").to_string();
    if (0..60).contains(&elapsed) {
        return tr!("tt-now").to_owned();
    }
    if (60..3600).contains(&elapsed) {
        return tr!("sound-explorer-ago", minutes = aurora_i18n::integer(elapsed / 60));
    }
    match (now.date_naive() - local.date_naive()).num_days() {
        0 => tr!("ui-chat-today-at", time = clock),
        1 => tr!("ui-chat-yesterday-at", time = clock),
        _ => date(time),
    }
}
fn lines(ui: &egui::Ui, p: &Palette, rect: egui::Rect, left: f32, right: f32, label: &str, detail: &str, hot: bool) -> bool {
    let width = (right - left).max(0.0);
    let ink = if hot { p.violet_light } else { p.ink };
    let title = widgets::elided_galley(ui, RichText::new(label).size(14.0).strong().color(ink), width);
    let sub = widgets::elided_galley(ui, RichText::new(detail).size(12.0).color(p.muted), width);
    let cut = title.elided || sub.elided;
    let top = rect.center().y - (title.size().y + sub.size().y + 5.0) * 0.5;
    let bottom = top + title.size().y + 5.0;
    ui.painter().galley(egui::pos2(left, top), title, ink);
    ui.painter().galley(egui::pos2(left, bottom), sub, p.muted);
    cut
}
// The journal stays local. Never query profile services for encounter data.
pub(crate) fn profile(ui: &mut egui::Ui, p: &Palette, world: &World, id: Uuid) {
    let h = &world.encounters;
    if id == world.agent_id || !world.encounters_allowed() || world.is_avatar_blocked(&id) || !world.rlva_can_name(id) {
        ui.label(tr!("encounters-private"));
        return;
    }
    if h.busy() {
        ui.label(tr!("common-loading"));
        return;
    }
    if h.failed() {
        ui.colored_label(p.warn, tr!("encounters-storage-error"));
    }
    let places = group(h.visits().iter(), true, Some(&Key::Person(id)));
    if places.is_empty() {
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "history", p.violet_light, 16.0);
            ui.colored_label(p.muted, tr!("encounters-empty"));
        });
        return;
    }
    ui.add_space(6.0);
    ui.strong(tr!("tt-profile-local"));
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.add_space(6.0);
    let now = chrono::Local::now();
    crate::ui::scroll_area::ScrollArea::vertical()
        .id_salt(("profile-encounters", id))
        .auto_shrink([false, false])
        .show_rows(ui, 62.0, places.len(), |ui, range| {
            for i in range {
                let g = &places[i];
                let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), egui::Sense::hover());
                rows::face(ui, p, rect, false, response.hovered());
                let left = rows::tile(ui, p, rect, None, "map-pin-filled", "", p.indigo);
                let detail = tr!(
                    "encounters-summary",
                    total = aurora_i18n::integer(g.count as i64),
                    last = relative(g.last, now)
                );
                lines(ui, p, rect, left, rect.right() - 10.0, &g.label, &detail, false);
                response.on_hover_ui(|ui| {
                    ui.strong(&g.label);
                    ui.label(tr!(
                        "encounters-first",
                        first = date(g.first),
                        total = aurora_i18n::integer(g.count as i64)
                    ));
                    ui.label(summary(g.count, g.last));
                });
            }
        });
}
pub(super) fn summary(count: usize, last: i64) -> String {
    tr!("encounters-summary", total = aurora_i18n::integer(count as i64), last = date(last))
}

#[derive(Default)]
pub(super) struct Journal {
    focus: Option<Key>,
    tab: usize,
    filter: String,
    confirm: bool,
    groups: Vec<Group>,
    totals: (usize, usize, usize),
    revision: Option<(Uuid, u64, usize)>,
}
impl Journal {
    pub(super) fn open(&mut self, id: Uuid) {
        self.select(Some(Key::Person(id)), 1);
    }
    pub(super) fn select(&mut self, key: Option<Key>, tab: usize) {
        self.tab = tab;
        self.focus = key;
        self.filter.clear();
        self.confirm = false;
        self.revision = None;
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        world: &World,
        pics: &HashMap<Uuid, egui::TextureHandle>,
        actions: &mut Vec<PeopleAction>,
    ) {
        let history = &world.encounters;
        if history.busy() {
            ui.label(tr!("common-loading"));
            return;
        }
        if history.failed() {
            ui.colored_label(p.danger, tr!("encounters-storage-error"));
        }
        if !world.encounters_allowed() {
            *self = Self::default();
            ui.label(tr!("encounters-private"));
            return;
        }
        if self.revision.is_some_and(|(id, _, _)| id != world.agent_id) {
            *self = Self::default();
        }
        let mut tab = self.tab;
        if widgets::wrapping_tabs(
            ui,
            p,
            &mut tab,
            &[
                (tr!("common-people"), true),
                (tr!("common-places"), true),
                (tr!("encounters-options"), true),
            ],
        ) {
            self.select(None, tab);
        }
        ui.add_space(6.0);
        if self.tab == 2 {
            options(ui, p, world, actions);
            return;
        }
        if history.mode() == Mode::Off {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!("encounters-paused")).color(p.muted));
                if ui.button(tr!("encounters-options")).clicked() {
                    self.select(None, 2);
                }
            });
            if self.tab == 2 {
                return;
            }
        }
        if let Some(Key::Person(id)) = &self.focus
            && (world.is_avatar_blocked(id) || !world.rlva_can_name(*id))
        {
            self.select(None, 0);
        }
        let revision = (world.agent_id, history.revision, world.mutes.len());
        if self.revision != Some(revision) {
            self.groups = group(
                history
                    .visits()
                    .iter()
                    .filter(|v| !world.is_avatar_blocked(&v.id) && world.rlva_can_name(v.id)),
                self.tab == 1,
                self.focus.as_ref(),
            );
            if self.focus.is_none() {
                let mut people = std::collections::HashSet::new();
                let mut places = std::collections::HashSet::new();
                let mut total = 0;
                for v in history
                    .visits()
                    .iter()
                    .filter(|v| !world.is_avatar_blocked(&v.id) && world.rlva_can_name(v.id))
                {
                    people.insert(v.id);
                    places.insert(&v.place);
                    total += 1;
                }
                self.totals = (people.len(), places.len(), total);
            }
            self.revision = Some(revision);
        }
        if self.focus.is_none() && self.totals.2 > 0 {
            ui.horizontal_wrapped(|ui| {
                for (icon, label, n) in [
                    ("users", tr!("common-people"), self.totals.0),
                    ("map-pin-filled", tr!("common-places"), self.totals.1),
                    ("history", tr!("encounters-tab"), self.totals.2),
                ] {
                    let (cell, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    super::radar::icon(ui, icon, cell, 14.0, p.violet_light);
                    ui.strong(aurora_i18n::integer(n as i64));
                    ui.colored_label(p.muted, label);
                    ui.add_space(6.0);
                }
            });
        }
        if let Some(focus) = self.focus.clone() {
            let label = match &focus {
                Key::Person(id) => history
                    .visits()
                    .iter()
                    .rev()
                    .find(|v| v.id == *id)
                    .map_or_else(|| world.social.name_of(id), |v| v.name.clone()),
                Key::Place(place) => place.label(),
            };
            let mut back = false;
            ui.horizontal_wrapped(|ui| {
                back = widgets::icon_button(ui, p, "arrow-left", tr!("common-back"), true);
                if let Key::Person(id) = &focus {
                    if ui
                        .add(egui::Label::new(RichText::new(label).strong().color(p.violet_light)).sense(egui::Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr!("common-view-profile"))
                        .clicked()
                    {
                        actions.push(PeopleAction::Profile(*id));
                    }
                } else {
                    ui.strong(label);
                }
                if let Key::Person(id) = focus
                    && widgets::icon_button(ui, p, "user-filled", tr!("common-view-profile"), true)
                {
                    actions.push(PeopleAction::Profile(id));
                }
                if let Key::Place(place) = &focus {
                    let mut excluded = history.excluded().contains(place);
                    if widgets::checkbox(ui, p, &mut excluded, tr!("encounters-exclude")).changed() {
                        actions.push(PeopleAction::Encounter(Change::Exclude(place.clone(), excluded)));
                    }
                }
            });
            if back {
                self.select(None, 1 - self.tab);
                return;
            }
            if let Some(first) = self.groups.iter().map(|g| g.first).min() {
                let total = self.groups.iter().map(|g| g.count).sum::<usize>();
                ui.label(
                    RichText::new(tr!(
                        "encounters-first",
                        first = date(first),
                        total = aurora_i18n::integer(total as i64)
                    ))
                    .small()
                    .color(p.muted),
                );
            }
        }
        if self.groups.is_empty() {
            ui.label(tr!("encounters-empty"));
            return;
        }
        if self.confirm {
            ui.label(if self.focus.is_some() {
                tr!("encounters-delete-selection")
            } else {
                tr!("encounters-delete-all")
            });
            ui.horizontal(|ui| {
                if widgets::action_button(ui, p, "trash-filled", tr!("common-delete"), widgets::ActionKind::Danger, Vec2::ZERO).clicked() {
                    actions.push(PeopleAction::Encounter(Change::Forget(self.focus.clone())));
                    self.select(None, self.tab);
                }
                if ui.button(tr!("common-cancel")).clicked() {
                    self.confirm = false;
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            widgets::clearable_search_box(
                ui,
                p,
                &mut self.filter,
                tr!("people-filter-short"),
                (ui.available_width() - 40.0).max(40.0),
            );
            if widgets::icon_button(ui, p, "trash-filled", tr!("common-delete"), true) {
                self.confirm = true;
            }
        });
        let filter = self.filter.trim().to_lowercase();
        let visible: Vec<_> = self
            .groups
            .iter()
            .filter(|g| filter.is_empty() || g.label.to_lowercase().contains(&filter))
            .collect();
        if visible.is_empty() {
            ui.horizontal_wrapped(|ui| {
                widgets::glyph(ui, "search-filled", p.violet_light, 16.0);
                ui.colored_label(p.muted, tr!("common-no-results"));
            });
            return;
        }
        let mut clicked = None;
        crate::ui::scroll_area::ScrollArea::vertical()
            .id_salt(("encounters", self.tab, &self.focus))
            .auto_shrink([false, false])
            .show_rows(ui, 58.0, visible.len(), |ui, range| {
                for i in range {
                    let g = visible[i];
                    let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), 58.0));
                    let id = ui.scope_id().with(("visit", &g.key));
                    let person = matches!(g.key, Key::Person(_));
                    let split = (rect.right() - 88.0).max(rect.center().x);
                    let mut main = rect;
                    let mut end = rect;
                    end.min.x = split;
                    if person {
                        main.max.x = split;
                    }
                    let primary = ui
                        .interact(main, id.with("primary"), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let more = person.then(|| {
                        ui.interact(end, id.with("history"), egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tr!("encounters-menu"))
                    });
                    let hot = primary.hovered();
                    let active = more.as_ref().is_some_and(egui::Response::hovered);
                    rows::face(ui, p, rect, false, hot || active);
                    // Reuse cached portraits without requesting profiles while browsing old encounters.
                    let left = match &g.key {
                        Key::Person(who) => {
                            let disc = egui::Rect::from_center_size(egui::pos2(rect.left() + 29.0, rect.center().y), Vec2::splat(40.0));
                            widgets::avatar_disc(ui, p, disc, pics.get(who), &g.label, false);
                            rect.left() + 60.0
                        }
                        Key::Place(_) => rows::tile(ui, p, rect, None, "map-pin-filled", "", p.indigo),
                    };
                    let cut = lines(
                        ui,
                        p,
                        rect,
                        left,
                        split - 5.0,
                        &g.label,
                        &relative(g.last, chrono::Local::now()),
                        hot,
                    );
                    let cell = |x| egui::Rect::from_center_size(egui::pos2(rect.right() - x, rect.center().y), Vec2::splat(18.0));
                    let tint = if active { p.violet_light } else { p.teal };
                    if end.width() >= 78.0 {
                        super::radar::icon(ui, "history", cell(74.0), 15.0, tint);
                        ui.painter().text(
                            cell(43.0).center(),
                            egui::Align2::CENTER_CENTER,
                            aurora_i18n::integer(g.count as i64),
                            egui::FontId::proportional(13.0),
                            tint,
                        );
                    }
                    super::radar::icon(ui, "chevron-right", cell(13.0), 15.0, if active || hot { p.ink } else { p.muted });
                    if more.is_some_and(|r| r.clicked()) {
                        clicked = Some(g.key.clone());
                    }
                    // Like LLAvatarActions::showProfile in llpanelpeople.cpp, target the clicked resident.
                    if primary.clicked() {
                        match &g.key {
                            Key::Person(who) => actions.push(PeopleAction::Profile(*who)),
                            Key::Place(_) => clicked = Some(g.key.clone()),
                        }
                    }
                    primary.on_hover_ui(|ui| {
                        if cut {
                            ui.strong(&g.label);
                        }
                        if person {
                            ui.label(tr!("common-view-profile"));
                        }
                        ui.label(tr!(
                            "encounters-first",
                            first = date(g.first),
                            total = aurora_i18n::integer(g.count as i64)
                        ));
                        ui.label(summary(g.count, g.last));
                    });
                }
            });
        if let Some(key) = clicked {
            self.select(Some(key), 1 - self.tab);
        }
    }
}

fn options(ui: &mut egui::Ui, p: &Palette, world: &World, actions: &mut Vec<PeopleAction>) {
    let h = &world.encounters;
    crate::ui::scroll_area::ScrollArea::vertical()
        .id_salt("encounter-options")
        .show(ui, |ui| {
            ui.strong(tr!("encounters-mode"));
            let mut mode = h.mode();
            for (value, label) in [
                (Mode::Off, tr!("common-disabled")),
                (Mode::Nearby, tr!("encounters-nearby")),
                (Mode::Direct, tr!("encounters-direct")),
            ] {
                if widgets::radio_value(ui, p, &mut mode, value, label).changed() {
                    actions.push(PeopleAction::Encounter(Change::Mode(mode)));
                }
            }
            ui.label(RichText::new(tr!("encounters-local")).small().color(p.muted));
            ui.add_space(8.0);
            ui.strong(tr!("encounters-keep"));
            let mut days = h.days();
            ui.horizontal_wrapped(|ui| {
                for n in [30u16, 90, 180, 0] {
                    let label = if n == 0 {
                        tr!("encounters-unlimited").to_owned()
                    } else {
                        n.to_string()
                    };
                    if widgets::radio_value(ui, p, &mut days, n, label).changed() {
                        actions.push(PeopleAction::Encounter(Change::Days(n)));
                    }
                }
            });
            ui.add_space(8.0);
            if let Some(place) = world.encounter_place() {
                ui.strong(place.label());
                let mut excluded = h.excluded().contains(&place);
                if widgets::checkbox(ui, p, &mut excluded, tr!("encounters-exclude")).changed() {
                    actions.push(PeopleAction::Encounter(Change::Exclude(place, excluded)));
                }
            }
            if !h.excluded().is_empty() {
                ui.strong(tr!("encounters-excluded"));
                for place in h.excluded() {
                    ui.horizontal(|ui| {
                        if widgets::icon_button(ui, p, "x", tr!("encounters-restore"), true) {
                            actions.push(PeopleAction::Encounter(Change::Exclude(place.clone(), false)));
                        }
                        ui.label(place.label());
                    });
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::encounters::Place;
    #[test]
    fn name_opens_profile_and_count_opens_places() {
        let mut frames = crate::ui::widgets::elide_tests::Frames::new();
        let theme = crate::theme::Theme::default();
        theme.apply(&frames.ctx, 1.0);
        let mut world = World::new(std::sync::Arc::new(crate::scene::avatar::AvatarLibrary::load()));
        world.agent_id = Uuid::from_u128(99);
        let who = Uuid::from_u128(42);
        let mut journal = Journal {
            revision: Some((world.agent_id, world.encounters.revision, world.mutes.len())),
            groups: vec![Group {
                key: Key::Person(who),
                label: "Demo Resident".into(),
                count: 23,
                first: 1,
                last: 2,
            }],
            ..Default::default()
        };
        let mut actions = vec![];
        let mut frame = |events| {
            frames.run(events, |ui| {
                ui.set_width(480.0);
                journal.show(ui, &theme.palette(), &world, &HashMap::new(), &mut actions);
            })
        };
        frame(vec![]);
        let labels = frame(vec![]);
        for label in ["Demo Resident", "23"] {
            let pos = labels.iter().find(|t| t.source == label).expect("row label").rect.center();
            for pressed in [true, false] {
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
        }
        assert!(matches!(actions.as_slice(),[PeopleAction::Profile(id)] if *id==who));
        assert_eq!(journal.focus, Some(Key::Person(who)));
        assert_eq!(journal.tab, 1);
    }
    #[test]
    fn reverse_lookup() {
        let visits = [(1, 1, 1), (2, 1, 2), (1, 2, 3), (1, 1, 4)].map(|(n, local, time)| Visit {
            id: Uuid::from_u128(n),
            name: n.to_string(),
            place: Place {
                region: "Demo".into(),
                parcel: local.to_string(),
                local,
            },
            time,
        });
        let places = group(visits.iter(), true, Some(&Key::Person(visits[0].id)));
        assert_eq!(places.len(), 2);
        assert_eq!((places[0].count, places[0].first, places[0].last), (2, 1, 4));
        let people = group(visits.iter(), false, Some(&places[0].key));
        assert_eq!(people.len(), 2);
        assert_eq!(people[0].key, Key::Person(visits[0].id));
        assert_eq!(people[1].count, 1);
    }
}

//! Local TT+ tools. No writes to inventory, object or profile metadata.
use crate::world::{
    World, appearance,
    inventory::{Inventory, actions},
};
use aurora_i18n::tr;
use chrono::Datelike;
use egui::{Color32, RichText, Ui};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashSet},
    path::PathBuf,
};
use uuid::Uuid;
type Ids = BTreeSet<Uuid>;
static WRITES: crate::save_retry::OwedFiles = crate::save_retry::OwedFiles::new("tt-tools", "TT+");
pub fn finish() {
    WRITES.finish();
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
struct Label {
    name: String,
    rgb: [u8; 3],
    entries: Ids,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
struct Wish {
    category: String,
    name: String,
    creator: Uuid,
    region: String,
    pos: [f32; 3],
    price: Option<i32>,
    notes: String,
    bought: bool,
    photo: String,
    texture: Option<Uuid>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    until: BTreeMap<Uuid, u64>,
    poses: BTreeMap<Uuid, BTreeMap<Uuid, Uuid>>,
    tags: Vec<Label>,
    mode: u8,
    muted: Ids,
    stars: Ids,
    ao: BTreeMap<Uuid, Uuid>,
    wishes: BTreeMap<Uuid, Wish>,
    dates: BTreeMap<Uuid, String>,
}
#[derive(Default)]
struct State {
    offline_sample: bool,
    pose_set: Option<Uuid>,
    editing: bool,
    by_type: bool,
    dup_query: String,
    raise: bool,
    raise_list: bool,
    list_open: bool,
    draft: Option<(Uuid, Wish)>,
    category: String,
    wish_query: String,
    grid: bool,
    focus_wish: Option<Uuid>,
    photos: BTreeMap<String, Option<egui::TextureHandle>>,
    close_groups: bool,
    preview: Option<(Uuid, egui::TextureHandle)>,
    db: Store,
    path: Option<PathBuf>,
    blocked: bool,
    dirty: bool,
    error: bool,
    open: bool,
    tab: usize,
    selected: Vec<Uuid>,
    filters: BTreeSet<usize>,
    query: String,
    name: String,
    rgb: [u8; 3],
    edit: Option<usize>,
    delete: Option<usize>,
    dup: Vec<(String, Vec<Uuid>)>,
    scanned: Option<u64>,
    buckets: BTreeMap<String, Vec<usize>>,
    bucket_key: Option<(u64, bool, String)>,
    base: Option<Uuid>,
    pending: Option<Uuid>,
    outfit: Option<Uuid>,
    friend_search: String,
    reminder: bool,
    last_date: Option<chrono::NaiveDate>,
    minutes: u32,
    confirm_close: Option<Vec<Uuid>>,
    remove: Option<Uuid>,
    import: Option<Vec<Label>>,
    file: Option<std::sync::mpsc::Receiver<FileResult>>,
    notice: String,
}
thread_local! {static TOOLS:RefCell<State>=RefCell::new(State::default());static STATUS:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}
pub fn login_status(ui: &mut Ui) {
    let choices = [
        tr!("tools-status"),
        tr!("tools-online"),
        tr!("common-do-not-disturb"),
        tr!("ui-bars-invisible"),
        tr!("common-away"),
    ];
    STATUS.with(|v| {
        let mut n = v.get();
        egui::ComboBox::from_id_salt("tt_login_status")
            .width(134.)
            .selected_text(choices[n])
            .show_ui(ui, |ui| {
                for (i, label) in choices.iter().enumerate() {
                    ui.selectable_value(&mut n, i, *label);
                }
            });
        v.set(n);
    });
}
pub fn login(w: &mut World, account: &std::path::Path) {
    use sha2::{Digest, Sha256};
    let grid = Sha256::digest(w.social_grid.as_bytes());
    let key = grid[..12].iter().map(|b| format!("{b:02x}")).collect::<String>();
    let path = account.join(format!("tt-tools-{key}.json"));
    crate::saves::wait_for(&path, crate::saves::BEFORE_READ);
    let mut s = State {
        path: Some(path.clone()),
        rgb: [93, 159, 238],
        minutes: 60,
        ..Default::default()
    };
    match WRITES.owed(&path).map_or_else(|| std::fs::read(path), Ok) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(db) => s.db = db,
            Err(_) => s.blocked = true,
        },
        Err(e) => s.blocked = e.kind() != std::io::ErrorKind::NotFound,
    }
    if std::env::var_os("AURORA_DEMO").is_some()
        && let Ok(tab) = std::env::var("AURORA_DEMO_TT_TOOLS")
    {
        s = State {
            open: true,
            offline_sample: true,
            tab: tab.parse().unwrap_or(0),
            minutes: 60,
            rgb: [93, 159, 238],
            ..Default::default()
        };
        if s.tab == 4 {
            s.tab = 0;
            s.open = false;
            s.list_open = true;
            s.grid = true;
        }
        for (name, rgb) in [
            ("Night out", [244, 107, 99]),
            ("Studio", [99, 159, 233]),
            ("Favorites", [141, 207, 110]),
        ] {
            s.db.tags.push(Label {
                name: name.into(),
                rgb,
                ..Default::default()
            });
        }
        for f in w.social.friends.iter().take(3) {
            s.db.dates.insert(f.id, "2014-12-31".into());
        }
        s.db.wishes.insert(
            Uuid::from_u128(1),
            Wish {
                name: "Aurora Borealis / Sky Pack".into(),
                region: "North Shore".into(),
                price: Some(280),
                texture: Some(DEMO_WISH_TEXTURE),
                ..Default::default()
            },
        );
    }
    changed();
    TOOLS.with(|t| *t.borrow_mut() = s);
    let mode = STATUS.with(|v| v.replace(0));
    match mode {
        1 => {
            w.set_invisible(false);
            w.set_dnd(false);
            w.set_away(false);
        }
        2 => w.set_dnd(true),
        3 => w.set_invisible(true),
        4 => w.set_away(true),
        _ => {}
    }
}
pub fn open(tab: usize) {
    TOOLS.with(|t| {
        let mut s = t.borrow_mut();
        if tab == 4 {
            s.list_open = true;
            s.raise_list = true;
        } else {
            s.open = true;
            s.tab = tab;
            s.raise = true;
        }
    });
}
pub fn select(ids: Vec<Uuid>) {
    TOOLS.with(|t| {
        let mut s = t.borrow_mut();
        s.edit = None;
        s.editing = false;
        s.delete = None;
        s.selected = ids;
        s.filters.clear();
        s.query.clear();
    });
    open(0);
}
pub fn muted(id: Uuid) -> bool {
    TOOLS.with(|t| {
        let s = t.borrow();
        s.db.muted.contains(&id)
            || s.db
                .until
                .get(&id)
                .is_some_and(|v| *v > crate::world::notification_history::now_secs())
    })
}
pub fn mute(id: Uuid) {
    TOOLS.with(|t| {
        let mut s = t.borrow_mut();
        if !s.db.muted.remove(&id)
            && !s
                .db
                .until
                .remove(&id)
                .is_some_and(|v| v > crate::world::notification_history::now_secs())
        {
            s.db.muted.insert(id);
        }
        s.dirty = true;
    });
}
pub fn favorite(id: Uuid) -> bool {
    TOOLS.with(|t| t.borrow().db.stars.contains(&id))
}
pub fn star(ui: &mut Ui, id: Uuid) {
    let on = favorite(id);
    if ui
        .selectable_label(on, format!("{} {}", if on { "★" } else { "☆" }, tr!("inventory-tab-favorites")))
        .clicked()
    {
        TOOLS.with(|t| {
            let mut s = t.borrow_mut();
            if !s.db.stars.remove(&id) {
                s.db.stars.insert(id);
            }
            s.dirty = true;
        });
    }
}
pub fn ao(inv: &Inventory, sets: &[crate::ao::Set]) -> Option<Uuid> {
    let base = appearance::base(inv)?;
    TOOLS.with(|t| {
        let mut s = t.borrow_mut();
        if Some(base) != s.base {
            s.base = Some(base);
            s.pending = s.db.ao.get(&base).copied();
        }
        let id = s.pending?;
        if sets.iter().any(|a| a.id == id) {
            s.pending = None;
            s.pose_set = Some(id);
            Some(id)
        } else {
            None
        }
    })
}
/// Prefer the clicked surface to the first face of a vendor or its linked root.
pub fn vendor_texture(te: &aurora_prim::te::TextureEntry, clicked: Option<usize>) -> Option<Uuid> {
    use aurora_prim::te::{BLANK_TEXTURE, DEFAULT_TEXTURE, IMG_DEFAULT, TRANSPARENT_TEXTURE, WATER_EXCLUSION_TEXTURE};
    clicked
        .and_then(|i| te.faces.get(i))
        .into_iter()
        .chain(te.faces.iter())
        .find(|f| {
            f.color[3] > 0.0
                && !f.texture.is_nil()
                && ![
                    DEFAULT_TEXTURE,
                    BLANK_TEXTURE,
                    TRANSPARENT_TEXTURE,
                    WATER_EXCLUSION_TEXTURE,
                    IMG_DEFAULT,
                ]
                .contains(&f.texture)
        })
        .map(|f| f.texture)
}

pub fn wish(w: &World, p: &aurora_net::build::ObjectProps, texture: Option<Uuid>) {
    TOOLS.with(|t| {
        let mut s = t.borrow_mut();
        let mut a = s.db.wishes.get(&p.object_id).cloned().unwrap_or_default();
        a.texture = texture
            .or_else(|| {
                let index = w.objects.index_of_uuid(&p.object_id)?;
                vendor_texture(w.objects.get(index)?.te.as_deref()?, None)
            })
            .or(a.texture);
        a.name = p.name.clone();
        a.creator = p.creator_id;
        a.region = w.region_name();
        a.pos = w.agent.position.to_array();
        a.price = (p.sale_type != 0).then_some(p.sale_price);
        s.draft = Some((p.object_id, a));
    });
    open(4);
}
pub fn linked(inv: &Inventory, ids: &[Uuid]) -> Vec<String> {
    let targets: HashSet<_> = ids.iter().copied().collect();
    let folders = ids.iter().any(|id| inv.folders.contains_key(id));
    let mut names = vec![];
    for f in inv
        .folders
        .values()
        .filter(|f| !f.library && f.info.type_default == appearance::FT_OUTFIT && !targets.contains(&f.info.id))
    {
        if f.items.iter().filter_map(|id| inv.items.get(id)).any(|a| {
            a.asset_type == 24
                && (targets.contains(&a.asset_id) || folders && actions::ancestors(inv, a.asset_id).any(|p| targets.contains(&p)))
        }) {
            names.push(f.info.name.clone());
        }
    }
    names.sort();
    names
}
fn incomplete(inv: &Inventory) -> bool {
    inv.folders.values().any(|f| {
        !f.library && f.info.type_default == appearance::FT_OUTFIT && !matches!(f.state, crate::world::inventory::FetchState::Fetched)
    })
}
pub fn check_outfits(inv: &Inventory, ids: &[Uuid]) -> bool {
    incomplete(inv) || !linked(inv, ids).is_empty()
}
pub fn warning(ui: &mut Ui, inv: &Inventory, ids: &[Uuid]) {
    if incomplete(inv) {
        ui.colored_label(ui.visuals().warn_fg_color, tr!("inventory-sync-incomplete"));
    }
    let names = linked(inv, ids);
    if !names.is_empty() {
        ui.colored_label(ui.visuals().warn_fg_color, format!("{} ({})", tr!("tools-linked"), names.len()));
        egui::ScrollArea::vertical().max_height(90.).show(ui, |ui| {
            for n in names {
                ui.label(n);
            }
        });
    }
}
pub struct Marks(Vec<(Color32, String, f32)>);
impl Marks {
    pub fn width(&self) -> f32 {
        self.0.iter().map(|t| t.2).sum()
    }
    pub fn draw(&self, ui: &Ui, mut x: f32, y: f32) -> f32 {
        for (c, n, width) in &self.0 {
            ui.painter().circle_filled(egui::pos2(x + 8., y), 3.7, *c);
            if !n.is_empty() {
                ui.painter().text(
                    egui::pos2(x + 15., y),
                    egui::Align2::LEFT_CENTER,
                    n,
                    egui::FontId::proportional(11.),
                    ui.visuals().text_color(),
                );
            }
            x += width;
        }
        self.width()
    }
}
pub fn marks(ui: &Ui, id: Uuid, room: f32) -> Marks {
    TOOLS.with(|t| {
        let s = t.borrow();
        let mut left = (room * 0.52).min(210.);
        let mut out = vec![];
        if s.db.mode != 2 {
            for tag in s.db.tags.iter().filter(|a| a.entries.contains(&id)) {
                if left < 15. {
                    break;
                }
                let mut n = String::new();
                let mut width = 15.;
                if s.db.mode == 1 {
                    let w = ui
                        .painter()
                        .layout_no_wrap(tag.name.clone(), egui::FontId::proportional(11.), Color32::WHITE)
                        .size()
                        .x
                        + 18.;
                    if w <= left {
                        width = w;
                        n = tag.name.clone();
                    }
                }
                left -= width;
                out.push((tag.color(), n, width));
            }
        }
        Marks(out)
    })
}
impl Label {
    fn color(&self) -> Color32 {
        let [r, g, b] = self.rgb;
        Color32::from_rgb(r, g, b)
    }
}
pub fn history(ui: &mut Ui, h: &mut crate::world::notification_history::History) {
    let id = ui.scope_id().with("tt-age");
    let mut days = ui.data(|d| d.get_temp::<u64>(id)).unwrap_or(7);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!("tools-days"));
        ui.add(egui::DragValue::new(&mut days).range(1..=29));
        ui.data_mut(|d| d.insert_temp(id, days));
        let cutoff = crate::world::notification_history::now_secs().saturating_sub(days * 86400);
        let count = h.entries().filter(|e| e.time < cutoff).count();
        ui.menu_button(format!("{} ({count})", tr!("common-delete")), |ui| {
            if ui
                .add_enabled(
                    count > 0 && !h.loading(),
                    egui::Button::new(format!("{} ({count})", tr!("common-delete"))),
                )
                .clicked()
            {
                h.remove_old(cutoff);
                ui.close();
            }
        });
    });
}
#[derive(Default)]
pub struct Output {
    pub images: Vec<Uuid>,
    pub preview: Option<Uuid>,
    pub props: Option<Uuid>,
    pub delete: Option<Uuid>,
    pub reveal: Option<Uuid>,
    pub tp: Option<(String, [f32; 3])>,
}
enum FileResult {
    Imported(Vec<Label>),
    Saved,
    Cancel,
    Error,
}
fn file(tags: Option<Vec<Label>>) -> std::sync::mpsc::Receiver<FileResult> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let dlg = rfd::FileDialog::new().add_filter("JSON", &["json"]);
        let result = if let Some(tags) = tags {
            if let Some(path) = dlg.set_file_name("TTPlus-tags.json").save_file() {
                if serde_json::to_vec_pretty(&tags)
                    .ok()
                    .is_some_and(|bytes| std::fs::write(path, bytes).is_ok())
                {
                    FileResult::Saved
                } else {
                    FileResult::Error
                }
            } else {
                FileResult::Cancel
            }
        } else if let Some(path) = dlg.pick_file() {
            let data = std::fs::metadata(&path)
                .ok()
                .filter(|m| m.len() <= 16 * 1024 * 1024)
                .and_then(|_| std::fs::read(path).ok())
                .and_then(|b| serde_json::from_slice::<Vec<Label>>(&b).ok());
            match data {
                Some(v) if v.len() <= 500 && v.iter().all(|l| valid(&l.name)) => FileResult::Imported(v),
                _ => FileResult::Error,
            }
        } else {
            FileResult::Cancel
        };
        let _ = tx.send(result);
    });
    rx
}
fn valid(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 40 && !name.chars().any(|c| c.is_control())
}

pub fn log_file(w: &World, id: Option<Uuid>) {
    let (_, src) = w.transcript_of(id);
    let ok = src
        .and_then(|a| a.latest_text_file())
        .is_some_and(|p| std::process::Command::new("notepad.exe").arg(p).spawn().is_ok());
    if !ok {
        TOOLS.with(|t| t.borrow_mut().notice = tr!("tools-nolog").to_string());
        open(3);
    }
}
fn scan(inv: &Inventory) -> Vec<(String, Vec<Uuid>)> {
    let mut assets = BTreeMap::<_, Vec<_>>::new();
    let mut names = BTreeMap::<_, Vec<_>>::new();
    for a in inv.items.values() {
        if matches!(a.asset_type, 24 | 25) || a.owner != inv.owner || actions::in_type(inv, a.id, 14) {
            continue;
        }
        if !a.asset_id.is_nil() {
            assets.entry((a.asset_type, a.asset_id)).or_default().push(a.id);
        }
        names.entry((a.asset_type, a.name.trim().to_lowercase())).or_default().push(a.id);
    }
    let mut rows = vec![];
    for ids in assets.into_values().filter(|v| v.len() > 1) {
        rows.push((tr!("tools-same").to_owned(), ids));
    }
    for ids in names.into_values().filter(|v| v.len() > 1) {
        let first = inv.items[&ids[0]].asset_id;
        if first.is_nil() || ids.iter().any(|id| inv.items[id].asset_id != first) {
            rows.push((tr!("tools-similar").to_owned(), ids));
        }
    }
    rows
}
fn path(inv: &Inventory, id: Uuid) -> String {
    let mut names: Vec<_> = actions::ancestors(inv, id)
        .skip(1)
        .take(100)
        .map(|p| actions::name(inv, p))
        .filter(|n| !n.is_empty())
        .collect();
    names.reverse();
    names.join(" / ")
}
fn duplicate_header(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    glyph: (&str, Color32),
    text: String,
    color: Color32,
    body: impl FnOnce(&mut Ui),
) {
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(id), false);
    let mut clicked = false;
    let row_id = state.id().with("row");
    let mut header = state.show_header(ui, |ui| {
        let start = ui.cursor().min;
        widgets::glyph(ui, glyph.0, glyph.1, 18.);
        let label = ui.add(
            egui::Label::new(RichText::new(&text).color(color).strong())
                .truncate()
                .selectable(false),
        );
        let rect = egui::Rect::from_min_max(start, label.rect.max).expand2(vec2(2., 4.));
        clicked = ui
            .interact(rect, row_id, egui::Sense::click())
            .on_hover_text(text)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
    });
    if clicked {
        header.toggle();
    }
    header.body(body);
}

fn entry(ui: &mut Ui, p: &Palette, inv: &Inventory, id: Uuid, out: &mut Output, dup: bool) {
    let it = inv.items.get(&id);
    let (ic, c) = it
        .map(|a| crate::ui::inventory::inventory_item_icon(inv, a, p))
        .unwrap_or(("folder-filled", p.violet_light));
    let name = actions::name(inv, id);
    let folder = path(inv, id);
    ui.push_id(id, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            widgets::glyph(ui, ic, c, 17.);
            let width = (ui.available_width() - if dup { 181. } else { 75. }).max(45.);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 4.;
                if ui
                    .add(
                        egui::Label::new(RichText::new(&name).color(p.ink).strong())
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_ui(|ui| {
                        ui.label(&name);
                        if let Some(perms) = crate::ui::inventory::permissions::Permissions::inventory(inv, id) {
                            ui.label(perms.tooltip());
                        }
                    })
                    .clicked()
                {
                    out.reveal = Some(id);
                }
                ui.add(egui::Label::new(RichText::new(&folder).size(11.).color(p.muted)).truncate())
                    .on_hover_text(&folder);
            });
            if icon(ui, p, "folder-open-filled", tr!("inventory-all")) {
                out.reveal = Some(id);
            }
            if it.is_some() && icon(ui, p, "eye-filled", tr!("import-preview")) {
                out.preview = Some(id);
            }
            if dup {
                if icon(ui, p, "info-circle-filled", tr!("common-properties")) {
                    out.props = Some(id);
                }
                if icon(ui, p, "copy-filled", tr!("inventory-copy-path")) {
                    ui.ctx().copy_text(format!("{folder} / {name}"));
                }
                if icon(ui, p, "trash-filled", tr!("common-delete")) {
                    out.delete = Some(id);
                }
            }
        });
    });
}
fn when(days: i64) -> String {
    match days {
        0 => tr!("inventory-group-today").into(),
        1 => tr!("search-aurora-tomorrow").into(),
        n => format!("+{n} {}", tr!("tools-day")),
    }
}
fn next_date(date: &str, today: chrono::NaiveDate) -> Option<i64> {
    let born = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    if born > today {
        return None;
    }
    (today.year()..=today.year() + 4)
        .find_map(|y| chrono::NaiveDate::from_ymd_opt(y, born.month(), born.day()).filter(|d| *d >= today))
        .map(|d| (d - today).num_days())
}
impl State {
    fn tags(&mut self, ui: &mut Ui, p: &Palette, inv: &Inventory, out: &mut Output) {
        ui.horizontal_wrapped(|ui| {
            if btn(ui, p, "plus", tr!("tt-new"), true) {
                self.editing = true;
                self.edit = None;
                self.name.clear();
            }
            ui.add_enabled_ui(self.file.is_none(), |ui| {
                if icon(ui, p, "download-filled", tr!("director-library-export")) {
                    self.file = Some(file(Some(self.db.tags.clone())));
                }
                if icon(ui, p, "upload", tr!("director-library-import")) {
                    self.file = Some(file(None));
                }
            });
            ui.separator();
            for (i, (ic, name)) in [
                ("dots", tr!("inventory-view-compact")),
                ("tag-filled", tr!("common-name")),
                ("eye-off", tr!("inventory-rights-hidden")),
            ]
            .into_iter()
            .enumerate()
            {
                if widgets::icon_toggle_sized(ui, p, ic, name, self.db.mode == i as u8, 28.) {
                    self.db.mode = i as u8;
                    self.dirty = true;
                }
            }
        });
        if self.editing {
            card(ui, p, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.color_edit_button_srgb(&mut self.rgb);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.name)
                            .hint_text(tr!("common-name"))
                            .char_limit(40)
                            .desired_width(176.),
                    );
                    let n = self.name.trim().to_owned();
                    let valid = valid(&n)
                        && !self
                            .db
                            .tags
                            .iter()
                            .enumerate()
                            .any(|(i, a)| Some(i) != self.edit && a.name.to_lowercase() == n.to_lowercase());
                    if ui
                        .add_enabled_ui(valid, |ui| {
                            btn(
                                ui,
                                p,
                                "check",
                                if self.edit.is_some() {
                                    tr!("common-save")
                                } else {
                                    tr!("common-add")
                                },
                                true,
                            )
                        })
                        .inner
                    {
                        let i = if let Some(i) = self.edit.take() {
                            let a = &mut self.db.tags[i];
                            a.name = n;
                            a.rgb = self.rgb;
                            i
                        } else {
                            self.db.tags.push(Label {
                                name: n,
                                rgb: self.rgb,
                                entries: self.selected.iter().copied().collect(),
                            });
                            self.db.tags.len() - 1
                        };
                        self.filters = BTreeSet::from([i]);
                        self.query.clear();
                        self.dirty = true;
                        self.editing = false;
                    }
                    if icon(ui, p, "x", tr!("common-cancel")) {
                        self.editing = false;
                        self.edit = None;
                    }
                });
            });
        }
        if !self.selected.is_empty() {
            ui.horizontal_wrapped(|ui| {
                widgets::glyph(ui, "check", p.teal, 15.);
                ui.label(format!("{} · {}", tr!("tt-selection"), self.selected.len()));
                if icon(ui, p, "x", tr!("common-reset")) {
                    self.selected.clear();
                }
            });
        }
        if let Some(tags) = &self.import {
            let count = tags.len();
            let mut take = false;
            let mut cancel = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} ({count})", tr!("tools-merge")));
                take = btn(ui, p, "check", tr!("common-apply"), true);
                cancel = btn(ui, p, "x", tr!("common-cancel"), false);
            });
            if take {
                for mut l in self.import.take().unwrap_or_default() {
                    l.name = l.name.trim().to_string();
                    if let Some(a) = self.db.tags.iter_mut().find(|a| a.name.to_lowercase() == l.name.to_lowercase()) {
                        a.entries.extend(l.entries)
                    } else {
                        self.db.tags.push(l)
                    }
                }
                self.dirty = true;
            }
            if cancel {
                self.import = None;
            }
        }
        ui.add_space(6.);
        let mut remove = None;
        let compact = ui.available_width() < 510.;
        let width = if compact {
            ui.available_width()
        } else {
            (ui.available_width() * 0.43).clamp(226., 315.)
        };
        let height = (ui.available_height() - 10.).clamp(170., 720.);
        let mut left = |ui: &mut Ui, this: &mut Self| {
            ui.set_width(width);
            if btn(ui, p, "tags-filled", tr!("tt-all-tags"), this.filters.is_empty()) {
                this.filters.clear();
            }
            egui::ScrollArea::vertical()
                .id_salt("labels")
                .max_height(if compact { 145. } else { height - 40. })
                .show(ui, |ui| {
                    for (i, a) in this.db.tags.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            let active = this.filters.contains(&i);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                dot(ui, a.color());
                                let space = ui.available_width() - if this.selected.is_empty() { 74. } else { 110. };
                                if ui
                                    .add_sized(
                                        [space.max(50.), 32.],
                                        egui::Button::new(format!("{}  ·  {}", a.name, a.entries.len()))
                                            .selected(active)
                                            .truncate(),
                                    )
                                    .on_hover_text(&a.name)
                                    .clicked()
                                {
                                    let multi = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                    if !multi {
                                        this.filters.clear();
                                    }
                                    if !active {
                                        this.filters.insert(i);
                                    } else {
                                        this.filters.remove(&i);
                                    }
                                }
                                if !this.selected.is_empty() {
                                    let on = this.selected.iter().all(|id| a.entries.contains(id));
                                    if icon(
                                        ui,
                                        p,
                                        if on { "minus" } else { "plus" },
                                        if on { tr!("common-remove") } else { tr!("common-add") },
                                    ) {
                                        if on {
                                            for id in &this.selected {
                                                a.entries.remove(id);
                                            }
                                        } else {
                                            a.entries.extend(&this.selected);
                                        }
                                        this.dirty = true;
                                    }
                                }
                                if icon(ui, p, "pencil-filled", tr!("common-edit")) {
                                    this.edit = Some(i);
                                    this.editing = true;
                                    this.name = a.name.clone();
                                    this.rgb = a.rgb;
                                }
                                if icon(ui, p, "trash-filled", tr!("common-delete")) {
                                    this.delete = Some(i);
                                }
                            });
                            if this.delete == Some(i) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(format!("{} {}?", tr!("common-delete"), a.name));
                                    if btn(ui, p, "trash-filled", tr!("common-yes"), false) {
                                        remove = Some(i);
                                    }
                                    if icon(ui, p, "x", tr!("common-no")) {
                                        this.delete = None;
                                    }
                                });
                            }
                        });
                    }
                });
        };
        let mut right = |ui: &mut Ui, this: &mut Self| {
            let q = this.query.trim().to_lowercase();
            let mut hits = Ids::new();
            for (i, a) in this.db.tags.iter().enumerate() {
                if !this.filters.is_empty() && !this.filters.contains(&i) {
                    continue;
                }
                for id in &a.entries {
                    if !(inv.items.contains_key(id) || inv.folders.contains_key(id))
                        || !this.filters.iter().all(|i| this.db.tags[*i].entries.contains(id))
                    {
                        continue;
                    }
                    if q.is_empty() || a.name.to_lowercase().contains(&q) || actions::name(inv, *id).to_lowercase().contains(&q) {
                        hits.insert(*id);
                    }
                }
            }
            let mut rows: Vec<_> = hits.into_iter().collect();
            rows.sort_by_cached_key(|id| actions::name(inv, *id).to_lowercase());
            ui.horizontal(|ui| {
                widgets::glyph(ui, "search-filled", p.muted, 16.);
                ui.add(
                    egui::TextEdit::singleline(&mut this.query)
                        .desired_width((ui.available_width() - 44.).max(40.))
                        .hint_text(tr!("common-search")),
                );
                ui.strong(rows.len().to_string());
            });
            if !this.filters.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for i in &this.filters {
                        let a = &this.db.tags[*i];
                        dot(ui, a.color());
                        ui.strong(&a.name);
                    }
                });
            }
            if rows.is_empty() {
                ui.weak(tr!("tt-empty"));
            }
            egui::ScrollArea::vertical()
                .id_salt("tag-results")
                .max_height(height - 70.)
                .show_rows(ui, 42., rows.len(), |ui, r| {
                    for i in r {
                        entry(ui, p, inv, rows[i], out, false);
                    }
                });
        };
        if compact {
            left(ui, self);
            ui.separator();
            right(ui, self);
        } else {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| left(ui, self));
                ui.separator();
                ui.vertical(|ui| right(ui, self));
            });
        }
        if let Some(i) = remove {
            self.db.tags.remove(i);
            self.edit = None;
            self.editing = false;
            self.delete = None;
            self.filters.clear();
            self.dirty = true;
        }
    }
    fn duplicates(&mut self, ui: &mut Ui, p: &Palette, inv: &Inventory, out: &mut Output) {
        ui.horizontal_wrapped(|ui| {
            if btn(ui, p, "refresh", tr!("area-search-refresh"), true) {
                self.dup = scan(inv);
                self.scanned = Some(inv.generation);
                self.bucket_key = None;
            }
            if btn(ui, p, "folder-filled", tr!("tt-folder"), !self.by_type) {
                self.by_type = false;
                self.bucket_key = None;
            }
            if btn(ui, p, "layout-grid-filled", tr!("common-type"), self.by_type) {
                self.by_type = true;
                self.bucket_key = None;
            }
        });
        ui.add_space(3.);
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                widgets::glyph(ui, "info-circle-filled", p.violet_light, 17.);
                ui.add(egui::Label::new(RichText::new(tr!("tools-check")).color(p.muted)).wrap());
            });
            if self.scanned.is_some_and(|g| g != inv.generation) {
                ui.horizontal(|ui| {
                    widgets::glyph(ui, "refresh", p.warn, 17.);
                    ui.add(egui::Label::new(RichText::new(tr!("tools-refresh")).color(p.warn)).wrap());
                });
            }
        });
        if self.scanned.is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "search-filled", p.violet_light, 16.);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.dup_query)
                        .hint_text(tr!("common-search"))
                        .desired_width(200.),
                )
                .changed()
            {
                self.bucket_key = None;
            }
            ui.strong(format!("{} · {}", tr!("tools-dup"), self.dup.len()));
        });
        ui.separator();
        let q = self.dup_query.trim().to_lowercase();
        let key = (inv.generation, self.by_type, q.clone());
        if self.bucket_key.as_ref() != Some(&key) {
            self.bucket_key = Some(key);
            let mut groups = BTreeMap::<String, Vec<usize>>::new();
            for (i, (_, ids)) in self.dup.iter().enumerate() {
                let mut buckets = BTreeSet::new();
                let mut hit = q.is_empty();
                for id in ids {
                    if let Some(a) = inv.items.get(id) {
                        let label = if self.by_type {
                            crate::ui::inventory::view::types()
                                .iter()
                                .find(|(t, _)| *t == a.inv_type)
                                .map(|(_, n)| *n)
                                .unwrap_or(tr!("common-unknown"))
                                .to_string()
                        } else {
                            path(inv, *id)
                        };
                        hit |= !hit && (a.name.to_lowercase().contains(&q) || label.to_lowercase().contains(&q));
                        buckets.insert(label);
                    }
                }
                if hit {
                    for b in buckets {
                        groups.entry(b).or_default().push(i);
                    }
                }
            }
            self.buckets = groups;
        }
        if self.buckets.is_empty() {
            ui.weak(tr!("tt-empty"));
        }
        for (folder, indices) in &self.buckets {
            ui.push_id((&folder, self.by_type), |ui| {
                let glyph = if self.by_type {
                    indices
                        .iter()
                        .flat_map(|&i| self.dup[i].1.iter())
                        .filter_map(|id| inv.items.get(id))
                        .find(|it| {
                            crate::ui::inventory::view::types()
                                .iter()
                                .any(|(t, n)| *t == it.inv_type && *n == folder.as_str())
                        })
                        .map(|it| crate::ui::inventory::inventory_item_icon(inv, it, p))
                        .unwrap_or(("layout-grid-filled", p.teal))
                } else {
                    ("folder-filled", p.violet_light)
                };
                duplicate_header(ui, "bucket", glyph, format!("{}   ·   {}", folder, indices.len()), p.ink, |ui| {
                    let mut page = ui
                        .data(|d| d.get_temp::<usize>(ui.scope_id()))
                        .unwrap_or(0)
                        .min((indices.len() - 1) / 50);
                    if indices.len() > 50 {
                        ui.horizontal(|ui| {
                            if icon(ui, p, "chevron-left", tr!("common-previous")) {
                                page = page.saturating_sub(1);
                            }
                            ui.label(format!("{} / {}", page + 1, indices.len().div_ceil(50)));
                            if icon(ui, p, "chevron-right", tr!("common-next")) {
                                page = (page + 1).min((indices.len() - 1) / 50);
                            }
                        });
                        ui.data_mut(|d| d.insert_temp(ui.scope_id(), page));
                    }
                    for &i in indices.iter().skip(page * 50).take(50) {
                        let (reason, ids) = &self.dup[i];
                        if let Some(first) = ids.iter().find(|id| inv.items.contains_key(id)) {
                            let glyph = crate::ui::inventory::inventory_item_icon(inv, &inv.items[first], p);
                            duplicate_header(
                                ui,
                                i,
                                glyph,
                                format!("{}   ×{}   ·   {}", actions::name(inv, *first), ids.len(), reason),
                                p.violet_light,
                                |ui| {
                                    for &id in ids {
                                        if inv.items.contains_key(&id) {
                                            entry(ui, p, inv, id, out, true);
                                        }
                                    }
                                },
                            );
                        }
                    }
                });
            });
        }
    }
    fn outfits(&mut self, ui: &mut Ui, p: &Palette, out: &mut Output, inv: &Inventory, sets: &[crate::ao::Set]) {
        ui.weak(tr!("tools-ao-help"));
        let mut list: Vec<_> = inv
            .folders
            .values()
            .filter(|f| !f.library && f.info.type_default == appearance::FT_OUTFIT && !actions::in_type(inv, f.info.id, 14))
            .collect();
        list.sort_by_key(|f| f.info.name.to_lowercase());
        if self.outfit.is_none() {
            self.outfit = appearance::base(inv).or_else(|| list.first().map(|f| f.info.id));
        }
        egui::ComboBox::from_id_salt("tt-outfit")
            .width(ui.available_width() - 12.)
            .selected_text(self.outfit.map(|id| actions::name(inv, id)).unwrap_or_default())
            .show_ui(ui, |ui| {
                for f in list {
                    ui.selectable_value(&mut self.outfit, Some(f.info.id), &f.info.name);
                }
            });

        let Some(id) = self.outfit else {
            ui.weak(tr!("tt-empty"));
            return;
        };
        let current = self.db.ao.get(&id).copied();
        ui.horizontal_wrapped(|ui| {
            if btn(ui, p, "power", tr!("tools-keep"), current.is_none()) {
                self.db.ao.remove(&id);
                self.dirty = true;
                if self.base == Some(id) {
                    self.pending = None;
                    self.pose_set = None;
                }
            }
            for a in sets {
                if btn(ui, p, "shirt-filled", &a.name, current == Some(a.id)) {
                    self.db.ao.insert(id, a.id);
                    if self.base == Some(id) {
                        self.pending = Some(a.id);
                    }
                    self.dirty = true;
                }
            }
        });
        if let Some(set) = sets.iter().find(|a| Some(a.id) == self.db.ao.get(&id).copied()) {
            ui.separator();
            title(ui, p, "player-play-filled", tr!("tt-poses"));
            let map = self.db.poses.entry(id).or_default();
            let mut any = false;
            for state in crate::ao::State::ALL {
                let Some(cfg) = set.states.get(&state) else { continue };
                let mut row = |slot: Uuid, label: String, options: Vec<(Uuid, &str, Uuid)>| {
                    if options.is_empty() {
                        return;
                    }
                    any = true;
                    ui.push_id(slot, |ui| {
                        let mut selected = map.get(&slot).copied();
                        let before = selected;
                        ui.horizontal_wrapped(|ui| {
                            widgets::glyph(ui, "player-play-filled", p.violet_light, 13.);
                            ui.add_sized([128., 26.], egui::Label::new(&label).truncate()).on_hover_text(&label);
                            let active = options.iter().find(|a| Some(a.0) == selected);
                            egui::ComboBox::from_id_salt("poses")
                                .width((ui.available_width() - 46.).max(125.))
                                .truncate()
                                .selected_text(active.map(|a| a.1).unwrap_or(tr!("common-default")))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut selected, None, tr!("common-default"));
                                    for &(key, name, _) in &options {
                                        ui.selectable_value(&mut selected, Some(key), name);
                                    }
                                });
                            if let Some((_, _, original)) = active
                                && icon(ui, p, "eye-filled", tr!("import-preview"))
                            {
                                out.preview = Some(*original);
                            }
                        });
                        if before != selected {
                            if let Some(value) = selected {
                                map.insert(slot, value);
                            } else {
                                map.remove(&slot);
                            }
                            self.dirty = true;
                            if self.base == Some(id) {
                                self.pending = Some(set.id);
                            }
                        }
                    });
                };
                row(
                    cfg.folder,
                    state.label().into(),
                    cfg.steps
                        .iter()
                        .filter_map(|s| Some((s.id, s.name.as_str(), s.members.first()?.original)))
                        .collect(),
                );
                for track in &cfg.tracks {
                    row(
                        track.id,
                        format!("{} · {}", state.label(), track.name),
                        track.members.iter().map(|a| (a.link, a.name.as_str(), a.original)).collect(),
                    );
                }
            }
            if !any {
                ui.weak(tr!("tt-no-poses"));
            }
        } else if sets.is_empty() {
            ui.weak(tr!("tt-no-poses"));
        }
    }
    fn chats(&mut self, ui: &mut Ui, p: &Palette, w: &mut World, chat: &mut crate::ui::chat::ChatUi) {
        ui.weak(tr!("tools-protect"));
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "clock-filled", p.violet_light, 17.);
            ui.add(egui::DragValue::new(&mut self.minutes).range(1..=1440));
            ui.label("min");
        });
        for (g, label) in [(true, tr!("tools-groups")), (false, tr!("tools-idle"))] {
            let ids = chat.tt_candidates(w, g, self.minutes);
            if ui
                .add_enabled_ui(!ids.is_empty(), |ui| {
                    btn(
                        ui,
                        p,
                        if g { "users" } else { "clock-filled" },
                        &format!("{label} ({})", ids.len()),
                        false,
                    )
                })
                .inner
            {
                self.confirm_close = Some(ids);
                self.close_groups = g;
            }
        }
        if let Some(ids) = self.confirm_close.clone() {
            ui.separator();
            for id in &ids {
                if w.rlva_can_name(*id) {
                    ui.label(w.transcript_of(Some(*id)).0);
                } else {
                    ui.label(tr!("common-unknown"));
                }
            }
            ui.horizontal(|ui| {
                if btn(ui, p, "check", tr!("common-close"), true) {
                    let allowed = chat.tt_candidates(w, self.close_groups, self.minutes);
                    for id in ids {
                        if allowed.contains(&id) {
                            chat.close_im(w, id);
                        }
                    }
                    self.confirm_close = None;
                }
                if btn(ui, p, "x", tr!("common-cancel"), false) {
                    self.confirm_close = None;
                }
            });
        }
        ui.separator();
        let mut remove = None;
        let now = crate::world::notification_history::now_secs();
        for id in self
            .db
            .muted
            .iter()
            .chain(self.db.until.iter().filter(|(_, end)| **end > now).map(|(id, _)| id))
        {
            ui.horizontal_wrapped(|ui| {
                if w.rlva_can_name(*id) {
                    w.social.want_name(*id);
                    widgets::glyph(ui, "bell-off", p.amber, 17.);
                    ui.label(w.social.name_of(id));
                    if let Some(end) = self.db.until.get(id) {
                        ui.weak(format!("{} min", end.saturating_sub(now).div_ceil(60)));
                    }
                } else {
                    ui.label(tr!("common-unknown"));
                }
                if btn(ui, p, "volume", tr!("tools-unmute"), false) {
                    remove = Some(*id);
                }
            });
        }
        if let Some(id) = remove {
            self.db.muted.remove(&id);
            self.db.until.remove(&id);
            self.dirty = true;
        }
    }

    fn wishes(&mut self, ui: &mut Ui, p: &Palette, w: &mut World, out: &mut Output, images: &WishImages) {
        if w.rlva.has("showloc") {
            ui.label("RLVa");
            return;
        }
        if let Some((id, mut a)) = self.draft.take() {
            let mut keep = true;
            card(ui, p, |ui| {
                title(ui, p, "heart-filled", tr!("tt-wish-add"));
                if a.photo.is_empty()
                    && let Some(texture) = a.texture
                {
                    if let Some(image) = images.get(&texture) {
                        ui.add(egui::Image::new(image).max_size(vec2(ui.available_width(), 150.)));
                    } else {
                        out.images.push(texture);
                    }
                }
                edit_wish(ui, p, w, &mut a, out);
                ui.horizontal_wrapped(|ui| {
                    if btn(ui, p, "check", tr!("common-save"), true) && !a.name.trim().is_empty() {
                        self.db.wishes.insert(id, a.clone());
                        self.dirty = true;
                        self.focus_wish = Some(id);
                        self.wish_query.clear();
                        self.category.clear();
                        keep = false;
                    }
                    if btn(ui, p, "x", tr!("common-cancel"), false) {
                        keep = false;
                    }
                });
            });
            if keep {
                self.draft = Some((id, a));
            }
            return;
        }
        let total: i64 = self
            .db
            .wishes
            .values()
            .filter(|a| !a.bought)
            .filter_map(|a| a.price)
            .map(i64::from)
            .sum();
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "search-filled", p.violet_light, 17.);
            ui.add(
                egui::TextEdit::singleline(&mut self.wish_query)
                    .hint_text(tr!("common-search"))
                    .desired_width(180.),
            );
            egui::ComboBox::from_id_salt("category")
                .width(125.)
                .truncate()
                .selected_text(if self.category.is_empty() {
                    tr!("common-category")
                } else {
                    &self.category
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.category, String::new(), tr!("common-all"));
                    for cat in self
                        .db
                        .wishes
                        .values()
                        .map(|a| &a.category)
                        .filter(|c| !c.is_empty())
                        .collect::<BTreeSet<_>>()
                    {
                        ui.selectable_value(&mut self.category, cat.clone(), cat);
                    }
                });
            if icon(ui, p, "layout-grid-filled", tr!("tools-wish")) {
                self.grid = true;
            }
            if icon(ui, p, "list-filled", tr!("tt-list")) {
                self.grid = false;
            }
            ui.label(
                RichText::new(format!("{} · {} {}", tr!("tt-wish-total"), w.grid_currency, total))
                    .color(p.teal)
                    .strong(),
            );
        });
        ui.weak(tr!("tools-wish-help"));
        ui.separator();
        let query = self.wish_query.trim().to_lowercase();
        let mut ids = Vec::new();
        for (id, a) in &self.db.wishes {
            if !self.category.is_empty() && self.category != a.category {
                continue;
            }
            let mut creator = String::new();
            if !a.creator.is_nil() && w.rlva_can_name(a.creator) {
                w.social.want_name(a.creator);
                creator = w.social.name_of(&a.creator).to_string();
            }
            if format!("{} {} {} {} {}", a.name, creator, a.notes, a.region, a.category)
                .to_lowercase()
                .contains(&query)
            {
                ids.push(*id);
            }
        }
        ids.sort_by_cached_key(|id| (self.db.wishes[id].bought, self.db.wishes[id].name.to_lowercase()));
        if ids.is_empty() {
            ui.weak(tr!("tt-empty"));
        }
        let cols = if self.grid {
            (ui.available_width() / 258.).floor().clamp(1., 4.) as usize
        } else {
            1
        };
        let mut remove = None;
        for row in ids.chunks(cols) {
            ui.columns(cols, |columns| {
                for (ui, &id) in columns.iter_mut().zip(row) {
                    let a = self.db.wishes.get_mut(&id).unwrap();
                    ui.push_id(id, |ui| {
                        card(ui, p, |ui| {
                            let visible = ui.is_rect_visible(ui.available_rect_before_wrap());
                            let remote = a.texture.and_then(|key| images.get(&key));
                            if visible
                                && remote.is_none()
                                && a.photo.is_empty()
                                && let Some(key) = a.texture
                            {
                                out.images.push(key);
                            }
                            if self.grid {
                                if !a.photo.is_empty()
                                    && !self.photos.contains_key(&a.photo)
                                    && ui.is_rect_visible(ui.available_rect_before_wrap())
                                {
                                    if self.photos.len() > 128 {
                                        self.photos.clear();
                                    }
                                    self.photos.insert(a.photo.clone(), load_photo(ui, &a.photo));
                                }
                                if let Some(tex) = self.photos.get(&a.photo).and_then(Option::as_ref).or(remote) {
                                    ui.vertical_centered(|ui| {
                                        if ui
                                            .add(
                                                egui::Image::new(tex)
                                                    .max_size(vec2(ui.available_width(), 144.))
                                                    .corner_radius(6)
                                                    .sense(egui::Sense::click()),
                                            )
                                            .on_hover_text(tr!("import-preview-image"))
                                            .clicked()
                                        {
                                            self.preview = Some((id, tex.clone()));
                                        }
                                    });
                                } else {
                                    ui.vertical_centered(|ui| {
                                        widgets::glyph(ui, "shopping-cart-filled", p.violet_light, 38.);
                                    });
                                }
                            }
                            if self.focus_wish == Some(id) {
                                ui.scroll_to_cursor(Some(egui::Align::Center));
                                self.focus_wish = None;
                            }
                            ui.horizontal(|ui| {
                                widgets::glyph(ui, "heart-filled", if a.bought { p.muted } else { p.rose }, 16.);
                                ui.add(egui::Label::new(RichText::new(&a.name).strong().size(15.)).truncate())
                                    .on_hover_text(&a.name);
                            });
                            ui.horizontal_wrapped(|ui| {
                                if let Some(price) = a.price {
                                    ui.colored_label(p.teal, format!("{} {}", w.grid_currency, price));
                                }
                                ui.weak(&a.category);
                            });
                            place(ui, p, w, a, out);
                            if !a.notes.is_empty() {
                                ui.label(&a.notes);
                            }
                            ui.horizontal_wrapped(|ui| {
                                self.dirty |= ui.checkbox(&mut a.bought, tr!("tools-bought")).changed();
                                if icon(ui, p, "pencil-filled", tr!("common-edit")) {
                                    self.draft = Some((id, a.clone()));
                                }
                                if (!a.photo.is_empty() || remote.is_some()) && icon(ui, p, "eye-filled", tr!("import-preview-image")) {
                                    self.preview = (!a.photo.is_empty())
                                        .then(|| load_photo(ui, &a.photo))
                                        .flatten()
                                        .or_else(|| remote.cloned())
                                        .map(|tex| (id, tex));
                                }
                                if icon(ui, p, "trash-filled", tr!("common-delete")) {
                                    self.remove = Some(id);
                                }
                            });
                            if self.remove == Some(id) {
                                ui.horizontal_wrapped(|ui| {
                                    if btn(ui, p, "trash-filled", tr!("common-delete"), false) {
                                        remove = Some(id);
                                    }
                                    if icon(ui, p, "x", tr!("common-cancel")) {
                                        self.remove = None;
                                    }
                                });
                            }
                        });
                    });
                }
            });
        }
        if let Some(id) = remove {
            self.db.wishes.remove(&id);
            self.remove = None;
            self.preview = None;
            self.dirty = true;
            self.category.clear();
        }
    }
    fn rez(&mut self, ui: &mut Ui, p: &Palette, w: &mut World) {
        ui.weak(tr!("tools-date"));
        let today = chrono::Local::now().date_naive();
        let mut remove = None;
        for (id, date) in &mut self.db.dates {
            if !w.social.is_friend(id) || !w.rlva_can_name(*id) {
                continue;
            }
            ui.push_id(*id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::glyph(ui, "cake", p.rose, 17.);
                    ui.strong(w.social.name_of(id));
                    if date.is_empty()
                        && let Some(p) = w.profiles.get(id)
                        && p.hide_age != Some(true)
                        && let Some(b) = p.born.and_then(|t| chrono::DateTime::from_timestamp(t as i64, 0))
                    {
                        *date = b.format("%Y-%m-%d").to_string();
                        self.dirty = true;
                    }
                    self.dirty |= ui
                        .add(
                            egui::TextEdit::singleline(date)
                                .char_limit(10)
                                .desired_width(104.)
                                .hint_text("YYYY-MM-DD"),
                        )
                        .changed();
                    if let Some(d) = next_date(date, today) {
                        ui.label(when(d));
                    } else {
                        ui.label("—");
                    }
                    if icon(ui, p, "x", tr!("common-remove")) {
                        remove = Some(*id);
                    }
                });
            });
        }
        if let Some(id) = remove {
            self.db.dates.remove(&id);
            self.dirty = true;
        }
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut self.friend_search).hint_text(tr!("common-search")));
        let query = self.friend_search.to_lowercase();
        for f in &w.social.friends {
            if !w.rlva_can_name(f.id) || self.db.dates.contains_key(&f.id) {
                continue;
            }
            let name = w.social.name_of(&f.id);
            if name.to_lowercase().contains(&query) && btn(ui, p, "user-plus", &name, false) {
                self.db.dates.insert(f.id, String::new());
                w.profiles.want(f.id);
                self.dirty = true;
            }
        }
    }
}
pub fn show(
    ctx: &egui::Context,
    p: &Palette,
    w: &mut World,
    sets: &[crate::ao::Set],
    chat: &mut crate::ui::chat::ChatUi,
    images: &WishImages,
) -> Output {
    let mut out = Output::default();
    TOOLS.with(|t| {
        let mut state = t.borrow_mut();
        let s = &mut *state;
        if let Some(rx) = &s.file
            && let Ok(result) = rx.try_recv()
        {
            s.file = None;
            match result {
                FileResult::Saved => s.notice = tr!("common-ok").to_owned(),
                FileResult::Imported(v) => s.import = Some(v),
                FileResult::Error => s.error = true,
                FileResult::Cancel => {}
            }
        }
        let today = chrono::Local::now().date_naive();
        if s.last_date != Some(today) && (!w.social.friends.is_empty() || s.db.dates.is_empty()) {
            s.last_date = Some(today);
            s.reminder =
                s.db.dates
                    .iter()
                    .any(|(id, d)| w.social.is_friend(id) && w.rlva_can_name(*id) && next_date(d, today).is_some_and(|n| n <= 7));
        }
        if s.offline_sample && w.inventory.items.values().count() >= 3 {
            s.offline_sample = false;
            s.selected = w
                .inventory
                .items
                .values()
                .filter(|a| !a.name.is_empty())
                .take(3)
                .map(|a| a.id)
                .collect();
            for (i, tag) in s.db.tags.iter_mut().enumerate() {
                tag.entries.extend(s.selected.iter().skip(i));
            }
            if s.tab == 1 {
                s.dup = scan(&w.inventory);
                s.scanned = Some(w.inventory.generation);
            }
        }
        if s.reminder && (!(s.open || s.list_open) || ctx.content_rect().width() > 1590.) {
            let mut visible = true;
            widgets::Floater::new("tt-days", tr!("tools-rez"), egui::pos2(16., 74.), vec2(310., 170.))
                .framed_header("cake")
                .auto_height()
                .show(ctx, p, &mut visible, |ui| {
                    ui.spacing_mut().item_spacing = vec2(7., 5.);
                    ui.add_space(6.);
                    egui::ScrollArea::vertical()
                        .max_height((ctx.content_rect().height() * 0.4).max(100.))
                        .show(ui, |ui| {
                            for (id, d) in &s.db.dates {
                                if w.social.is_friend(id)
                                    && w.rlva_can_name(*id)
                                    && let Some(n) = next_date(d, today)
                                    && n <= 7
                                {
                                    ui.horizontal_wrapped(|ui| {
                                        widgets::glyph(ui, "cake", p.rose, 16.);
                                        ui.strong(w.social.name_of(id));
                                        ui.colored_label(p.teal, when(n));
                                    });
                                }
                            }
                        });
                });
            s.reminder = visible;
        }
        if s.open {
            let mut visible = true;
            let size = vec2(
                (ctx.content_rect().width() - 42.).clamp(390., 958.),
                (ctx.content_rect().height() - 140.).clamp(310., 594.),
            );
            let mut f = widgets::Floater::new("tt-tools", tr!("tools-title"), ctx.content_rect().center() - size * 0.5, size)
                .framed_header("settings-filled")
                .steady_size();
            f.min_size = vec2(385., 361.);
            if s.raise {
                widgets::open_floater(ctx, "tt-tools", &mut visible);
                s.raise = false;
            }
            f.show(ctx, p, &mut visible, |ui| {
                egui::Frame::new()
                    .fill(p.navy.gamma_multiply(0.55))
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.spacing_mut().item_spacing = vec2(12., 11.);
                        let width = ui.available_width();
                        let h = ui.available_height().max(180.);
                        let narrow = width < 740. || h < 325.;
                        let nav = if narrow { 54. } else { 200. };
                        let tabs = [
                            ("tags-filled", tr!("tools-tags")),
                            ("copy-filled", tr!("tools-dup")),
                            ("shirt-filled", tr!("tools-ao")),
                            ("messages-filled", tr!("common-conversations")),
                            ("heart-filled", tr!("tools-wish")),
                            ("cake", tr!("tools-rez")),
                        ];
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(vec2(nav, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                                egui::Frame::new()
                                    .fill(p.navy.gamma_multiply(0.82))
                                    .inner_margin(6)
                                    .corner_radius(10)
                                    .show(ui, |ui| {
                                        ui.set_width(nav - 12.);
                                        ui.set_min_height(h - 12.);
                                        ui.spacing_mut().item_spacing.y = if h < 345. { 7. } else { 12. };
                                        for (i, (ic, label)) in tabs.iter().enumerate() {
                                            if matches!(i, 2 | 3) && h > 390. {
                                                ui.add_space(4.);
                                                ui.separator();
                                                ui.add_space(4.);
                                            }
                                            let on = s.tab == i;
                                            let click = navigation(ui, p, ic, label, on, narrow, nav - 12.);
                                            if click {
                                                if i == 4 {
                                                    s.list_open = true;
                                                    s.raise_list = true;
                                                } else {
                                                    s.tab = i;
                                                    s.confirm_close = None;
                                                    s.notice.clear();
                                                }
                                            }
                                        }
                                    });
                            });
                            ui.vertical(|ui| {
                                ui.set_width((width - nav - 22.).max(180.));
                                let (ic, label) = tabs[s.tab];
                                title(ui, p, ic, label);
                                ui.separator();
                                if s.blocked || s.error {
                                    ui.colored_label(p.danger, tr!("tools-error"));
                                }
                                if !s.notice.is_empty() {
                                    ui.label(&s.notice);
                                }
                                if s.tab < 3 && w.rlva.has("showinv") {
                                    ui.label("RLVa");
                                    return;
                                }
                                egui::ScrollArea::vertical()
                                    .id_salt(s.tab)
                                    .max_height((h - 62.).max(105.))
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| match s.tab {
                                        0 => s.tags(ui, p, &w.inventory, &mut out),
                                        1 => s.duplicates(ui, p, &w.inventory, &mut out),
                                        2 => s.outfits(ui, p, &mut out, &w.inventory, sets),
                                        3 => s.chats(ui, p, w, chat),
                                        _ => s.rez(ui, p, w),
                                    });
                            });
                        });
                    });
            });
            s.open = visible;
            if !visible {
                s.selected.clear();
                s.confirm_close = None;
                s.delete = None;
                s.edit = None;
                s.editing = false;
                s.name.clear();
                s.notice.clear();
            }
        }
        if s.list_open {
            let size = vec2(
                (ctx.content_rect().width() - 40.).clamp(365., 775.),
                (ctx.content_rect().height() - 120.).clamp(310., 594.),
            );
            let mut visible = true;
            if s.raise_list {
                widgets::open_floater(ctx, "tt-wishes", &mut visible);
                s.raise_list = false;
            }
            let mut f = widgets::Floater::new("tt-wishes", tr!("tools-wish"), ctx.content_rect().center() - size * 0.5, size)
                .framed_header("heart-filled")
                .steady_size();
            f.min_size = vec2(355., 290.);
            f.show(ctx, p, &mut visible, |ui| {
                egui::Frame::new()
                    .fill(p.navy.gamma_multiply(0.55))
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.spacing_mut().item_spacing = vec2(12., 11.);
                        if s.blocked || s.error {
                            ui.colored_label(p.danger, tr!("tools-error"));
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("tt-wishes-list")
                            .auto_shrink([false, true])
                            .show(ui, |ui| s.wishes(ui, p, w, &mut out, images));
                    });
            });
            if visible
                && !w.rlva.has("showloc")
                && let Some((id, tex)) = &s.preview
            {
                let mut close = false;
                let modal = widgets::Modal::new(egui::Id::unique("tt-wish-preview")).show(ctx, |ui| {
                    let bounds = ctx.content_rect().size() * 0.72;
                    let width = bounds.x.min(620.);
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = vec2(12., 12.);
                    ui.horizontal(|ui| {
                        close = icon(ui, p, "x", tr!("common-close"));
                        if let Some(a) = s.db.wishes.get(id) {
                            ui.add(egui::Label::new(RichText::new(&a.name).strong()).truncate())
                                .on_hover_text(&a.name);
                        }
                    });
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(vec2(width, bounds.y))
                                .maintain_aspect_ratio(true)
                                .corner_radius(8),
                        );
                    });
                });
                if close || modal.should_close() {
                    s.preview = None;
                }
            }
            s.list_open = visible;
            if !visible {
                s.draft = None;
                s.remove = None;
                s.photos.clear();
                s.preview = None;
            }
        }
        if s.dirty && !s.blocked {
            changed();
            s.dirty = false;
            if let Some(path) = &s.path {
                s.error = serde_json::to_vec(&s.db)
                    .map_err(std::io::Error::other)
                    .and_then(|b| WRITES.write(path, b))
                    .is_err();
            }
        }
    });
    out
}

use crate::{
    theme::Palette,
    ui::{menu, widgets},
};
use egui::vec2;
fn btn(ui: &mut Ui, p: &Palette, ic: &str, title: &str, active: bool) -> bool {
    let w = (widgets::action_button_fit(ui, ic, title) + 10.).min(ui.max_rect().width().max(80.));
    widgets::action_button(
        ui,
        p,
        ic,
        title,
        if active {
            widgets::ActionKind::Primary
        } else {
            widgets::ActionKind::Flat
        },
        vec2(w, 34.),
    )
    .on_hover_text(title)
    .clicked()
}
fn icon(ui: &mut Ui, p: &Palette, ic: &str, tip: &str) -> bool {
    widgets::icon_button_sized(ui, p, ic, tip, true, 28.)
}
fn title(ui: &mut Ui, p: &Palette, ic: &str, name: &str) {
    ui.horizontal_wrapped(|ui| {
        widgets::glyph(ui, ic, p.violet_light, 19.);
        ui.label(RichText::new(name).strong().color(p.ink).size(16.));
    });
}
fn card(ui: &mut Ui, p: &Palette, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(p.raised.gamma_multiply(0.65))
        .inner_margin(12)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        });
    ui.add_space(3.);
}
thread_local! {static REV:std::cell::Cell<u64>=const{std::cell::Cell::new(1)};}
pub fn revision() -> u64 {
    REV.with(|v| v.get())
}
fn changed() {
    REV.with(|v| v.set(v.get().wrapping_add(1)));
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TagFilter {
    mode: u8,
    names: BTreeSet<String>,
    every: bool,
}
impl TagFilter {
    pub fn active(&self) -> bool {
        self.mode != 0 || !self.names.is_empty()
    }
    // The inventory walk runs on Rayon workers. Take one immutable snapshot on the UI thread.
    pub fn snapshot(&self) -> impl Fn(Uuid) -> bool + Sync {
        let active = self.active();
        let invert = self.mode == 2;
        let ids = if active {
            TOOLS.with(|t| {
                let state = t.borrow();
                self.matching(&state.db.tags)
            })
        } else {
            Ids::new()
        };
        move |id| !active || ids.contains(&id) != invert
    }
    fn matching(&self, tags: &[Label]) -> Ids {
        let mut ids = Ids::new();
        if self.mode == 0 && self.every {
            for (i, name) in self.names.iter().enumerate() {
                let Some(tag) = tags.iter().find(|a| &a.name == name) else {
                    return Ids::new();
                };
                if i == 0 {
                    ids.clone_from(&tag.entries);
                } else {
                    ids.retain(|id| tag.entries.contains(id));
                }
            }
        } else {
            for a in tags.iter().filter(|a| self.mode != 0 || self.names.contains(&a.name)) {
                ids.extend(&a.entries);
            }
        }
        ids
    }
    pub fn controls(&mut self, ui: &mut Ui, p: &Palette) {
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "tag-filled", p.violet_light, 16.);
            let caption = match self.mode {
                1 => tr!("tt-tagged").to_owned(),
                2 => tr!("tt-untagged").to_owned(),
                _ if !self.names.is_empty() => self.names.iter().cloned().collect::<Vec<_>>().join(", "),
                _ => tr!("tt-all-tags").to_owned(),
            };
            egui::ComboBox::from_id_salt("tt-filter")
                .width(200.)
                .truncate()
                .selected_text(&caption)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| {
                    for (m, label) in [tr!("common-all"), tr!("tt-tagged"), tr!("tt-untagged")].into_iter().enumerate() {
                        if ui.selectable_label(m as u8 == self.mode && self.names.is_empty(), label).clicked() {
                            self.names.clear();
                            self.mode = m as u8;
                        }
                    }
                    ui.separator();
                    TOOLS.with(|t| {
                        for a in &t.borrow().db.tags {
                            let mut on = self.names.contains(&a.name);
                            ui.horizontal(|ui| {
                                dot(ui, a.color());
                                if ui.checkbox(&mut on, &a.name).changed() {
                                    self.mode = 0;
                                    if on {
                                        self.names.insert(a.name.clone());
                                    } else {
                                        self.names.remove(&a.name);
                                    }
                                }
                            });
                        }
                    });
                })
                .response
                .on_hover_text(caption);
            if self.names.len() > 1 {
                ui.selectable_value(&mut self.every, false, tr!("tt-any"));
                ui.selectable_value(&mut self.every, true, tr!("tt-every"));
            }
        });
    }
}
fn dot(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(13., 18.), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 5., c);
}
pub fn tag_menu(ui: &mut Ui, p: &Palette, ids: Vec<Uuid>) {
    if menu::item(ui, p, "settings-filled", tr!("tt-manage")) {
        select(ids.clone());
    }
    if menu::item(ui, p, "plus", tr!("tt-new")) {
        select(ids.clone());
        TOOLS.with(|t| {
            let mut s = t.borrow_mut();
            s.edit = None;
            s.name.clear();
            s.editing = true;
        });
    }
    menu::separator(ui, p);
    TOOLS.with(|t| {
        let mut state = t.borrow_mut();
        let s = &mut *state;
        egui::ScrollArea::vertical().max_height(340.).show(ui, |ui| {
            for a in &mut s.db.tags {
                let count = ids.iter().filter(|id| a.entries.contains(*id)).count();
                let on = count == ids.len();
                let label = if !on && count > 0 {
                    format!("{}  ({count}/{})", a.name, ids.len())
                } else {
                    a.name.clone()
                };
                if menu::tag_toggle(ui, p, a.color(), &label, on) {
                    if on {
                        for id in &ids {
                            a.entries.remove(id);
                        }
                    } else {
                        a.entries.extend(&ids);
                    }
                    s.dirty = true;
                    changed();
                }
            }
        });
        if s.db.tags.iter().any(|a| ids.iter().any(|id| a.entries.contains(id))) {
            menu::separator(ui, p);
            if menu::item(ui, p, "x", tr!("tt-strip")) {
                for a in &mut s.db.tags {
                    for id in &ids {
                        a.entries.remove(id);
                    }
                }
                s.dirty = true;
                changed();
            }
        }
    });
}
pub fn chat_commands(ui: &mut Ui, p: &Palette, w: &World, id: Uuid) {
    if muted(id) {
        if menu::item(ui, p, "volume", tr!("tools-unmute")) {
            mute(id);
        }
    } else {
        if menu::item(ui, p, "bell-off", tr!("tools-mute")) {
            mute(id);
        }
        menu::submenu(ui, p, "clock-filled", tr!("tt-timed"), true, |ui| {
            for (duration, text) in [(900, "15 min"), (3600, "1 h"), (28800, "8 h"), (86400, "24 h")] {
                if menu::item(ui, p, "bell-off", text) {
                    TOOLS.with(|t| {
                        let mut s = t.borrow_mut();
                        s.db.until.insert(id, crate::world::notification_history::now_secs() + duration);
                        s.dirty = true;
                    });
                }
            }
        });
    }
    if w.chat_log.cfg.log_im && menu::item(ui, p, "folder-open-filled", tr!("tools-log")) {
        log_file(w, Some(id));
    }
}
pub fn apply_poses(runtime: &mut crate::ao::runtime::Runtime, set: &crate::ao::Set) {
    TOOLS.with(|t| {
        let mut s = t.borrow_mut();
        if s.pose_set != Some(set.id) {
            return;
        }
        s.pose_set = None;
        if let Some(base) = s.base
            && let Some(map) = s.db.poses.get(&base)
        {
            for (&state, cfg) in &set.states {
                if let Some(step) = map.get(&cfg.folder)
                    && let Some(i) = cfg.steps.iter().position(|v| v.id == *step)
                {
                    runtime.choose(state, cfg.folder, i);
                }
                for track in &cfg.tracks {
                    if let Some(step) = map.get(&track.id)
                        && let Some(i) = track.members.iter().position(|v| v.link == *step)
                    {
                        runtime.choose(state, track.id, i);
                    }
                }
            }
        }
    });
}

type WishImages = std::collections::HashMap<Uuid, egui::TextureHandle>;
pub const DEMO_WISH_TEXTURE: Uuid = Uuid::from_u128(0x295ab941_0965_4636_b43c_1789c14cce52);
fn load_photo(ui: &Ui, path: &str) -> Option<egui::TextureHandle> {
    let mut reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    if !matches!(reader.format(), Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits);
    let im = reader.decode().ok()?.thumbnail(320, 200).to_rgba8();
    Some(ui.ctx().load_texture(
        "tt-wish",
        egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], &im),
        Default::default(),
    ))
}
fn place(ui: &mut Ui, p: &Palette, w: &mut World, a: &Wish, out: &mut Output) {
    if !a.creator.is_nil() && w.rlva_can_name(a.creator) {
        w.social.want_name(a.creator);
        ui.horizontal_wrapped(|ui| {
            if icon(ui, p, "user-filled", tr!("inventory-profile")) {
                crate::ui::context::request(ui.ctx(), crate::ui::context::CtxAction::Profile(a.creator));
            }
            ui.label(w.social.name_of(&a.creator));
        });
    }
    ui.horizontal_wrapped(|ui| {
        if btn(ui, p, "send-filled", tr!("common-teleport"), false) {
            out.tp = Some((a.region.clone(), a.pos));
        }
        ui.weak(&a.region);
    });
}
fn edit_wish(ui: &mut Ui, p: &Palette, w: &mut World, a: &mut Wish, out: &mut Output) {
    ui.add(
        egui::TextEdit::singleline(&mut a.name)
            .hint_text(tr!("common-name"))
            .desired_width(f32::INFINITY),
    );
    place(ui, p, w, a, out);
    ui.horizontal_wrapped(|ui| {
        widgets::glyph(ui, "tag-filled", p.violet_light, 16.);
        ui.add(
            egui::TextEdit::singleline(&mut a.category)
                .hint_text(tr!("common-category"))
                .desired_width(145.),
        );
        let mut known = a.price.is_some();
        if ui.checkbox(&mut known, tr!("area-search-price")).changed() {
            a.price = known.then_some(0);
        }
        if let Some(price) = &mut a.price {
            ui.label(&w.grid_currency);
            ui.add(egui::DragValue::new(price).range(0..=i32::MAX));
        }
    });
    ui.add(
        egui::TextEdit::multiline(&mut a.notes)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text(tr!("common-notes")),
    );
    ui.horizontal_wrapped(|ui| {
        if btn(ui, p, "photo-filled", tr!("bug-attach-image"), false)
            && let Some(path) = rfd::FileDialog::new().add_filter("PNG / JPEG", &["png", "jpg", "jpeg"]).pick_file()
        {
            a.photo = path.to_string_lossy().to_string();
        }
        if !a.photo.is_empty() {
            if icon(ui, p, "x", tr!("common-remove")) {
                a.photo.clear();
            }
            ui.label(
                std::path::Path::new(&a.photo)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .as_ref(),
            );
        }
    });
}

fn navigation(ui: &mut Ui, p: &Palette, ic: &str, label: &str, on: bool, narrow: bool, width: f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(width, if narrow { 36. } else { 42. }), egui::Sense::click());
    let resp = resp.on_hover_text(label).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let paint = ui.painter();
    if on || resp.hovered() || resp.has_focus() {
        paint.rect_filled(r, 8., if on { p.violet.gamma_multiply(0.45) } else { p.raised });
    }
    if on {
        paint.rect_filled(
            egui::Rect::from_center_size(egui::pos2(r.left() + 2., r.center().y), vec2(3., 19.)),
            2.,
            p.violet_light,
        );
    }
    let center = if narrow {
        r.center()
    } else {
        egui::pos2(r.left() + 23., r.center().y)
    };
    widgets::paint_glyph(paint, ic, center, 17., if on { p.violet_light } else { p.muted });
    if !narrow {
        let mut job =
            egui::text::LayoutJob::single_section(label.to_owned(), egui::TextFormat::simple(egui::FontId::proportional(13.), p.ink));
        job.wrap = egui::text::TextWrapping::truncate_at_width((width - 54.).max(20.));
        let text = paint.layout_job(job);
        paint.galley(egui::pos2(r.left() + 46., r.center().y - text.size().y * 0.5), text, p.ink);
    }
    resp.clicked()
}

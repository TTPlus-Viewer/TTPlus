//! TT+ update state shared by login and preferences. Only the companion
//! verifies releases and stages files. UI events carry no network URLs.
use super::widgets::{self, ActionKind};
use crate::theme::Palette;
use aurora_i18n::tr;
use egui::{Context, Ui, Vec2};
use std::sync::{LazyLock, Mutex, Once};

#[derive(Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Empty,
    Current,
    Available,
    Download,
    Ready,
    Failed,
    Unconfigured,
}

#[derive(Clone, Default)]
struct State {
    phase: Phase,
    installed: String,
    channel: String,
    available: String,
    notes: String,
    signature: String,
    required: bool,
    bytes: u64,
    total: u64,
    open: bool,
}

static DATA: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
fn state() -> std::sync::MutexGuard<'static, State> {
    DATA.lock().unwrap_or_else(|e| e.into_inner())
}

fn version(release: &serde_json::Value) -> Option<String> {
    Some(format!("v{} · #{}", release["version"].as_str()?, release["sequence"].as_u64()?))
}

fn receive(s: &mut State, event: &serde_json::Value, fetch: bool) -> Option<bool> {
    let release = &event["release"];
    match event["status"].as_str()? {
        "installed" => {
            s.installed = version(release)?;
            s.channel = match release["channel"].as_str()? {
                "ea" => "TT+",
                "stable" => "Stable",
                "dev" => "DEV",
                _ => return None,
            }
            .into();
            if !fetch {
                s.notes = release["notes"].as_str().unwrap_or_default().into();
            }
            return Some(false);
        }
        "available" if !fetch => {
            s.available = version(release)?;
            s.signature = event["id"].as_str()?.into();
            s.required = release["required"].as_bool()?;
            s.notes = release["notes"].as_str()?.into();
            s.phase = Phase::Available;
            s.open = true;
        }
        "progress" if fetch => {
            let bytes = event["bytes"].as_u64()?;
            let total = event["total"].as_u64()?;
            if total == 0 || bytes > total {
                return None;
            }
            s.bytes = bytes;
            s.total = total;
            return Some(false);
        }
        "ready" if fetch => {
            s.phase = Phase::Ready;
            s.open = true;
        }
        "current" if !fetch => s.phase = Phase::Current,
        "empty" if !fetch => s.phase = Phase::Empty,
        "unconfigured" => s.phase = Phase::Unconfigured,
        "failed" => {
            s.phase = Phase::Failed;
            s.open = true;
        }
        _ => return None,
    }
    Some(true)
}

fn run(ctx: &Context, signature: Option<String>) -> Option<()> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let fetch = signature.is_some();
    let mut cmd = Command::new(std::env::current_exe().ok()?.with_file_name("TTPlusActivation.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if let Some(id) = signature {
        cmd.arg("--fetch").arg(std::process::id().to_string()).arg(id);
    } else {
        cmd.arg("--updates");
    }
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut complete = false;
    for line in BufReader::new(child.stdout.take()?).lines().map_while(Result::ok) {
        let Ok(value) = serde_json::from_str(&line) else {
            break;
        };
        let Some(done) = receive(&mut state(), &value, fetch) else {
            break;
        };
        ctx.request_repaint();
        if done {
            complete = true;
            break;
        }
    }
    let _ = child.wait();
    complete.then_some(())
}

fn start(ctx: &Context, fetch: bool) {
    if cfg!(test) {
        return;
    }
    let mut s = state();
    if matches!(s.phase, Phase::Checking | Phase::Download | Phase::Ready) || (fetch && s.phase != Phase::Available) {
        return;
    }
    if std::env::var_os("AURORA_DEMO").is_some() {
        s.installed = format!("v{} · #1", aurora_version::version());
        s.channel = "TT+".into();
        s.phase = Phase::Empty;
        let demo = serde_json::json!({"kind":"important","text":{"it":{"title":tr!("tt-up-check"),"body":tr!("tt-up-intro")}}});
        *NEWS.lock().unwrap_or_else(|e| e.into_inner()) = vec![Article { data: demo, picture: None }].into();
        return;
    }
    if !fetch {
        refresh_news(ctx);
    }
    let signature = fetch.then(|| s.signature.clone());
    if !fetch {
        s.available.clear();
        s.required = false;
        s.signature.clear();
    }
    s.bytes = 0;
    s.total = 0;
    s.phase = if fetch { Phase::Download } else { Phase::Checking };
    drop(s);
    let ctx = ctx.clone();
    if std::thread::Builder::new()
        .name("tt-release".into())
        .spawn(move || {
            if run(&ctx, signature).is_none() {
                let mut s = state();
                s.phase = Phase::Failed;
                s.open |= fetch;
                ctx.request_repaint();
            }
        })
        .is_err()
    {
        state().phase = Phase::Failed;
    }
}

fn phase_icon(phase: Phase) -> &'static str {
    match phase {
        Phase::Checking | Phase::Idle => "refresh",
        Phase::Empty => "info-circle-filled",
        Phase::Failed | Phase::Unconfigured => "alert-triangle-filled",
        Phase::Available | Phase::Download => "download-filled",
        Phase::Ready | Phase::Current => "circle-check-filled",
    }
}

#[test]
fn check_mark_only_for_completed_updates() {
    for phase in [
        Phase::Idle,
        Phase::Checking,
        Phase::Empty,
        Phase::Unconfigured,
        Phase::Failed,
        Phase::Available,
        Phase::Download,
    ] {
        assert_ne!(phase_icon(phase), "circle-check-filled");
    }
    for phase in [Phase::Current, Phase::Ready] {
        assert_eq!(phase_icon(phase), "circle-check-filled");
    }
}

fn status(s: &State, p: &Palette) -> (&'static str, egui::Color32) {
    match s.phase {
        Phase::Idle => (tr!("tt-up-check"), p.muted),
        Phase::Checking => (tr!("ui-login-checking"), p.muted),
        Phase::Empty => (tr!("tt-update-none"), p.muted),
        Phase::Unconfigured => (tr!("tt-up-config"), p.warn),
        Phase::Failed => (tr!("tt-update-retry"), p.warn),
        Phase::Available => (tr!("update-title"), p.amber),
        Phase::Download => (tr!("update-downloading"), p.violet_light),
        Phase::Ready => (tr!("tt-release-ready"), p.success),
        Phase::Current => (tr!("ui-login-up-to-date"), p.success),
    }
}

// Editorial notices never change the signed update state or provide executable links.
struct Article {
    data: serde_json::Value,
    picture: Option<egui::TextureHandle>,
}
static NEWS: LazyLock<Mutex<std::sync::Arc<Vec<Article>>>> = LazyLock::new(|| Mutex::new(Default::default()));
static NEWS_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static NEWS_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn picture(ctx: &Context, encoded: &str) -> Option<egui::TextureHandle> {
    use base64::Engine;
    if encoded.len() > 120000 {
        return None;
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&raw), image::ImageFormat::Jpeg)
        .into_dimensions()
        .ok()?;
    if !(1..=960).contains(&w) || !(1..=540).contains(&h) {
        return None;
    }
    let pixels = image::load_from_memory_with_format(&raw, image::ImageFormat::Jpeg)
        .ok()?
        .into_rgba8();
    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], pixels.as_raw());
    Some(ctx.load_texture("tt-news", img, egui::TextureOptions::LINEAR))
}
fn get_news(ctx: &Context) -> Option<Vec<Article>> {
    let mut cmd = std::process::Command::new(std::env::current_exe().ok()?.with_file_name("TTPlusActivation.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd.arg("--news").output().ok()?;
    if !out.status.success() || out.stdout.len() > 1500000 {
        return None;
    }
    let data: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).ok()?;
    Some(
        data.into_iter()
            // Older welcome posts were sent to every channel, including stable.
            .filter(|article| !legacy_announcement(article))
            .take(6)
            .filter_map(|mut value| {
                let picture = value.as_object_mut()?.remove("image").and_then(|v| picture(ctx, v.as_str()?));
                Some(Article { data: value, picture })
            })
            .collect(),
    )
}
fn refresh_news(ctx: &Context) {
    if cfg!(test) {
        return;
    }
    use std::sync::atomic::Ordering::Relaxed;
    if NEWS_BUSY.swap(true, Relaxed) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("tt_news_refresh"), std::time::Instant::now()));
    let ctx = ctx.clone();
    if std::thread::Builder::new()
        .name("tt-news".into())
        .spawn(move || {
            let result = get_news(&ctx);
            NEWS_FAILED.store(result.is_none(), Relaxed);
            if let Some(items) = result {
                *NEWS.lock().unwrap_or_else(|e| e.into_inner()) = items.into();
            }
            NEWS_BUSY.store(false, Relaxed);
            ctx.request_repaint();
        })
        .is_err()
    {
        NEWS_BUSY.store(false, Relaxed);
        NEWS_FAILED.store(true, Relaxed);
    }
}
fn articles(ui: &mut Ui, p: &Palette, s: &State) {
    if std::env::var_os("AURORA_DEMO").is_none() {
        let due = ui
            .ctx()
            .data(|d| d.get_temp::<std::time::Instant>(egui::Id::unique("tt_news_refresh")))
            .is_some_and(|t| t.elapsed().as_secs() >= 120);
        if due {
            refresh_news(ui.ctx());
        }
    }
    let items = NEWS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if NEWS_FAILED.load(std::sync::atomic::Ordering::Relaxed) {
        ui.colored_label(p.muted, tr!("tt-news-offline"));
    }
    for item in items.iter() {
        let text = &item.data["text"];
        let lang = aurora_i18n::language();
        let loc = if lang.starts_with("en-") { "en" } else { lang };
        let entry = text.get(loc).or_else(|| text.get("it")).or_else(|| text.get("en"));
        let Some(entry) = entry else { continue };
        let (tag, tint) = match item.data["kind"].as_str() {
            Some("important") => (tr!("tt-news-important"), p.warn),
            Some("maintenance") => (tr!("tt-news-maintenance"), p.amber),
            _ => (tr!("ui-login-news"), p.violet_light),
        };
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "article-filled", tint, 16.);
            ui.colored_label(tint, tag);
        });
        ui.add(egui::Label::new(egui::RichText::new(entry["title"].as_str().unwrap_or_default()).strong().size(15.)).wrap());
        if let Some(pic) = &item.picture {
            let size = pic.size_vec2();
            let scale = (ui.available_width() / size.x).min(155. / size.y).min(1.);
            ui.image((pic.id(), size * scale));
        }
        ui.add(egui::Label::new(entry["body"].as_str().unwrap_or_default()).wrap());
        ui.add_space(12.);
    }
    if !s.notes.trim().is_empty() {
        ui.strong(tr!("update-release-notes"));
        ui.label(&s.notes);
    } else if items.is_empty() {
        ui.label(tr!("tt-up-intro"));
    }
}

fn first(ctx: &Context) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if !std::env::current_exe().is_ok_and(|exe| exe.with_file_name("TTPlusManualUpdates.txt").exists()) {
            start(ctx, false);
        }
    });
}

pub(super) fn login_button(ui: &mut Ui, p: &Palette, size: Vec2) {
    first(ui.ctx());
    let s = state().clone();
    let (msg, color) = status(&s, p);
    widgets::glyph(ui, phase_icon(s.phase), color, 14.);
    let label = if s.phase == Phase::Available {
        tr!("update-title")
    } else {
        tr!("tt-up-check")
    };
    let kind = if s.phase == Phase::Available {
        ActionKind::Primary
    } else {
        ActionKind::Flat
    };
    let short = ui.ctx().content_rect().width() < 580.;
    if widgets::action_button(
        ui,
        p,
        if s.phase == Phase::Available {
            "download-filled"
        } else {
            "refresh"
        },
        if short { "" } else { label },
        kind,
        if short { Vec2::splat(30.) } else { size },
    )
    .on_hover_text(format!("{label}\n{msg}"))
    .clicked()
    {
        state().open = true;
        if !matches!(s.phase, Phase::Available | Phase::Ready) {
            start(ui.ctx(), false);
        }
    }
}

fn heading(ui: &mut Ui, p: &Palette) {
    ui.horizontal(|ui| {
        widgets::glyph(ui, "article-filled", p.violet_light, 18.);
        ui.heading(format!("{} TT+", tr!("ui-login-news")));
    });
}

pub(super) fn sidebar(ui: &mut Ui, p: &Palette, height: f32) -> bool {
    first(ui.ctx());
    let s = state().clone();
    heading(ui, p);
    ui.add_space(6.);
    let (msg, color) = status(&s, p);
    ui.horizontal_wrapped(|ui| {
        widgets::glyph(ui, phase_icon(s.phase), color, 16.);
        ui.colored_label(color, msg);
    });
    if !s.available.is_empty() {
        ui.strong(&s.available);
    }
    crate::ui::scroll_area::ScrollArea::vertical()
        .max_height((height - 128.).max(40.))
        .show(ui, |ui| {
            articles(ui, p, &s);
        });
    if widgets::action_button(
        ui,
        p,
        "download-filled",
        tr!("update-settings"),
        ActionKind::Flat,
        Vec2::new(0., 30.),
    )
    .clicked()
    {
        state().open = true;
    }
    false
}

pub(super) fn panel(ui: &mut Ui, p: &Palette) {
    first(ui.ctx());
    let s = state().clone();
    heading(ui, p);
    ui.add_space(10.);
    ui.horizontal_wrapped(|ui| {
        widgets::glyph(ui, "circle-check-filled", p.violet_light, 16.);
        ui.colored_label(p.muted, tr!("tt-up-installed"));
        ui.strong(if s.installed.is_empty() {
            aurora_version::version()
        } else {
            &s.installed
        });
        ui.colored_label(p.violet_light, &s.channel);
    });
    let (msg, color) = status(&s, p);
    ui.add_space(6.);
    ui.horizontal_wrapped(|ui| {
        widgets::glyph(ui, phase_icon(s.phase), color, 16.);
        ui.colored_label(color, msg);
    });
    if !s.available.is_empty() {
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "download-filled", p.amber, 16.);
            ui.colored_label(p.muted, tr!("tt-up-available"));
            ui.strong(&s.available);
        });
    }
    if s.required {
        ui.colored_label(p.warn, tr!("tt-release-required"));
    }
    if s.phase == Phase::Download {
        let fraction = s.bytes as f32 / s.total.max(1) as f32;
        widgets::progress(ui, p, "tt_update_transfer", fraction, ui.available_width(), "{}", None);
        if s.total > 0 {
            ui.label(tr!(
                "update-transfer",
                downloaded = aurora_i18n::number(s.bytes as f64 / 1e6, 1),
                total = aurora_i18n::number(s.total as f64 / 1e6, 1)
            ));
        }
    }
    ui.add_space(10.);
    widgets::divider(ui, p);
    crate::ui::scroll_area::ScrollArea::vertical()
        .id_salt("tt_release_notes")
        .max_height((ui.ctx().content_rect().height() * 0.22).clamp(50., 180.))
        .show(ui, |ui| {
            articles(ui, p, &s);
        });
    ui.add_space(8.);
    widgets::divider(ui, p);
    ui.horizontal_wrapped(|ui| {
        for (icon, label, reports) in [
            ("world-filled", tr!("tt-official-site"), false),
            ("bug-filled", tr!("bug-title"), true),
        ] {
            if widgets::action_button(ui, p, icon, label, ActionKind::Flat, Vec2::new(0., 30.)).clicked() {
                website(ui.ctx(), reports);
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let size = Vec2::new(0., 32.);
        if s.phase == Phase::Available
            && widgets::action_button(ui, p, "download-filled", tr!("ui-login-download-update"), ActionKind::Primary, size).clicked()
        {
            start(ui.ctx(), true);
        }
        if widgets::action_button_if(
            ui,
            p,
            "refresh",
            tr!("tt-up-check"),
            ActionKind::Flat,
            size,
            !matches!(s.phase, Phase::Checking | Phase::Download | Phase::Ready),
        )
        .clicked()
        {
            start(ui.ctx(), false);
        }
    });
}

pub(super) fn site_url(reports: bool) -> String {
    let lang = match aurora_i18n::language() {
        "en" | "en-AU" | "en-GB" => String::new(),
        lang => format!("{lang}/"),
    };
    let section = if reports { "reports/" } else { "" };
    #[cfg(feature = "auroratt-activation")]
    if reports && let Some(id) = super::license::report_user_id() {
        return format!("{}{lang}{section}#ttid={id}", crate::links::WEBSITE);
    }
    format!("{}{lang}{section}", crate::links::WEBSITE)
}

pub(crate) fn website(ctx: &Context, reports: bool) {
    ctx.open_url(egui::OpenUrl::new_tab(site_url(reports)));
}

#[cfg(test)]
pub(super) fn take_open() -> bool {
    std::mem::take(&mut state().open)
}

pub(super) fn open() {
    state().open = true;
}

pub(crate) fn dialog(ctx: &Context, p: &Palette) {
    static DEMO: Once = Once::new();
    DEMO.call_once(|| {
        if std::env::var_os("AURORA_DEMO").is_some() && std::env::var("AURORA_DEMO_LOGIN").as_deref() == Ok("updates") {
            open();
        }
    });
    if !state().open {
        return;
    }
    let response = widgets::Modal::new(egui::Id::unique("tt_release_dialog")).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 72.).clamp(180., 480.));
        panel(ui, p);
        ui.add_space(8.);
        if ui.button(tr!("common-close")).clicked() {
            state().open = false;
        }
    });
    if response.should_close() {
        state().open = false;
    }
}

fn legacy_announcement(article: &serde_json::Value) -> bool {
    if article["kind"] == "important" || article["kind"] == "maintenance" {
        return false;
    }
    article["text"].as_object().is_some_and(|translations| {
        translations.values().filter_map(|entry| entry["title"].as_str()).any(|title| {
            let t = title.trim().to_ascii_lowercase();
            t.contains("early access") || t.strip_prefix("ea").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        })
    })
}

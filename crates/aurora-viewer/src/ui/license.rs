//! Translation service activation. The one-time code only travels over stdin.
use super::widgets;
use crate::theme::Palette;
use aurora_i18n::tr;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct License {
    state: String,
    plan: String,
    user_id: Option<String>,
    avatar_trial: bool,
    next_plan: Option<String>,
    expires: Option<i64>,
    remaining: Option<i64>,
    quota: Option<i64>,
}
#[derive(Default)]
struct State {
    info: License,
    checked: Option<Instant>,
    pending: bool,
    notified: u8,
    code: String,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}
fn valid(s: &State) -> bool {
    s.info.state == "active" && s.info.plan == "DEV" && s.checked.is_some_and(|t| t.elapsed() < Duration::from_secs(120))
}
pub(crate) fn dev() -> bool {
    valid(&state())
}
fn request(code: &str) -> Option<License> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(std::env::current_exe().ok()?.with_file_name("TTPlusActivation.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sent = child.stdin.take().is_some_and(|mut input| writeln!(input, "{code}").is_ok());
    let output = child.wait_with_output().ok()?;
    if !sent || !output.status.success() {
        let state = match output.status.code() {
            Some(10) => "offline",
            Some(11) => "denied",
            _ => "device",
        };
        return Some(License {
            state: state.into(),
            ..Default::default()
        });
    }
    serde_json::from_slice(&output.stdout).ok()
}
fn launch(s: &mut State, code: String) {
    if s.pending || std::env::var_os("AURORA_DEMO").is_some() {
        return;
    }
    s.pending = true;
    if std::thread::Builder::new()
        .name("license".into())
        .spawn(move || {
            let result = request(&code);
            let mut s = state();
            s.info = result.unwrap_or_else(|| License {
                state: "device".into(),
                ..Default::default()
            });
            s.checked = Some(Instant::now());
            s.pending = false;
        })
        .is_err()
    {
        s.pending = false;
        s.info.state = "offline".into();
        s.checked = Some(Instant::now())
    }
}
fn valid_user_id(id: &str) -> bool {
    id.len() == 12
        && id.starts_with("TT-")
        && id
            .bytes()
            .enumerate()
            .skip(3)
            .all(|(i, b)| if i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

pub(super) fn report_user_id() -> Option<String> {
    state().info.user_id.clone().filter(|id| valid_user_id(id))
}

pub(crate) fn avatar_trial() -> bool {
    let s = state();
    s.info.avatar_trial && matches!(s.info.state.as_str(), "active" | "empty")
        && matches!(s.info.plan.as_str(), "BETA" | "EarlyAccess")
}
pub(crate) fn translation_available() -> bool {
    let s = state();
    valid(&s)
        || s.info.state == "active"
            && matches!(s.info.plan.as_str(), "BETA" | "EarlyAccess" | "Lite" | "Plus" | "Pro")
            && s.info.remaining.unwrap_or_default() > 0
            && s.checked.is_some_and(|t| t.elapsed() < Duration::from_secs(120))
}
pub(crate) fn refresh_after_job() {
    let mut s = state();
    if !s.pending {
        launch(&mut s, String::new());
    }
}
pub(crate) fn tick() {
    let mut s = state();
    if !s.pending && s.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(90)) {
        launch(&mut s, String::new());
    }
}
fn status(tag: &str) -> &'static str {
    match tag {
        "active" => tr!("tt-license-active"),
        "expired" => tr!("tt-license-expired"),
        "suspended" => tr!("tt-license-suspended"),
        "revoked" => tr!("tt-license-revoked"),
        "empty" => tr!("tt-license-empty"),
        "denied" => tr!("tt-license-denied"),
        "paused" => tr!("tt-license-paused"),
        "offline" => tr!("tt-license-unreachable"),
        "device" => tr!("tt-license-device-error"),
        _ => tr!("tt-license-none"),
    }
}
pub(crate) fn login_dialog(ctx: &egui::Context, p: &Palette, open: &mut bool) {
    tick();
    let mut close = false;
    let response = widgets::Modal::new(egui::Id::unique("license_login_dialog"))
        .login_surface(p)
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 60.0).clamp(160.0, 490.0));
            ui.spacing_mut().item_spacing.y = 9.0;
            ui.horizontal(|ui| {
                widgets::glyph(ui, "key-filled", p.violet_light, 26.0);
                ui.heading(tr!("tt-license-title"));
            });
            crate::ui::scroll_area::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 155.).max(95.))
                .auto_shrink([false, true])
                .show(ui, |ui| panel(ui, p));
            close = ui.button(tr!("common-close")).clicked();
        });
    if close || response.should_close() {
        *open = false;
        state().code.clear();
    }
}

pub(crate) fn panel(ui: &mut egui::Ui, p: &Palette) {
    tick();
    ui.spacing_mut().item_spacing.y = 9.;
    let mut s = state();
    let l = &s.info;
    ui.horizontal_wrapped(|ui| {
        let active = l.state == "active";
        let tone = if active {
            p.teal
        } else if matches!(l.state.as_str(), "" | "none") {
            p.violet_light
        } else {
            p.warn
        };
        widgets::glyph(
            ui,
            if active {
                "circle-check-filled"
            } else if matches!(l.state.as_str(), "" | "none") {
                "shield-lock-filled"
            } else {
                "alert-triangle-filled"
            },
            tone,
            26.,
        );
        ui.add(egui::Label::new(egui::RichText::new(status(&l.state)).strong().size(16.).color(tone)).wrap());
        if !l.plan.is_empty() {
            widgets::glyph(ui, "ticket-filled", p.violet_light, 19.0);
            ui.strong(if matches!(l.plan.as_str(), "BETA" | "EarlyAccess") {
                "Early Access"
            } else {
                l.plan.as_str()
            });
        }
        if s.pending {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
    });
    if let Some(id) = l.user_id.as_deref().filter(|id| valid_user_id(id)) {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(p.muted, tr!("tt-user-id"));
            ui.strong(id);
            if widgets::action_button(ui, p, "copy", tr!("common-copy"), widgets::ActionKind::Flat, egui::vec2(0., 30.)).clicked() {
                ui.ctx().copy_text(id.to_owned());
            }
        });
        ui.add(egui::Label::new(egui::RichText::new(tr!("tt-user-id-help")).small().color(p.muted)).wrap());
    }
    if let (Some(left), Some(q)) = (l.remaining, l.quota) {
        ui.add_space(3.);
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "coin-filled", p.violet_light, 19.);
            ui.colored_label(p.muted, tr!("tt-license-left"));
            ui.label(egui::RichText::new(format!("{left} / {q}")).strong().size(19.).color(p.ink));
        });
        widgets::progress(
            ui,
            p,
            "license-remaining",
            (left as f32 / q.max(1) as f32).clamp(0.0, 1.0),
            ui.available_width(),
            "",
            Some(if left <= q / 5 { p.warn } else { p.teal }),
        );
    }
    if let Some(t) = l.expires.and_then(|t| chrono::DateTime::from_timestamp(t, 0)) {
        ui.horizontal_wrapped(|ui| {
            widgets::glyph(ui, "calendar-filled", p.violet_light, 18.);
            ui.colored_label(p.muted, tr!("tt-license-expiry"));
            ui.strong(t.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string());
        });
    }
    if l.plan == "DEV" {
        ui.label(tr!("tt-license-unlimited"));
    }
    if let Some(next) = &l.next_plan {
        ui.label(format!(
            "{} · {}",
            tr!("tt-license-next"),
            if next == "EarlyAccess" { "Early Access" } else { next.as_str() }
        ));
    }
    if l.state == "active" {
        if l.remaining.zip(l.quota).is_some_and(|(left, q)| left <= q / 5) {
            ui.colored_label(p.warn, tr!("tt-license-low"));
        }
        if l.expires.is_some_and(|t| t <= chrono::Utc::now().timestamp() + 259200) {
            ui.colored_label(p.warn, tr!("tt-license-soon"));
        }
    }
    ui.add_space(4.);
    if widgets::action_button(
        ui,
        p,
        "external-link-filled",
        tr!("tt-account-open"),
        widgets::ActionKind::Flat,
        egui::vec2(0., 32.),
    )
    .clicked()
    {
        let path = match aurora_i18n::language() {
            lang @ ("de" | "es" | "fr" | "it" | "ja" | "nb" | "pl" | "pt-BR" | "pt-PT" | "ru" | "tr" | "uk"
            | "zh-Hans" | "zh-Hant") => format!("/{lang}/account/"),
            _ => "/account/".to_owned(),
        };
        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://ttplus.download{path}")));
    }
    ui.label(egui::RichText::new(tr!("tt-account-info")).small().color(p.ink));
    ui.add_space(4.);
    widgets::divider(ui, p);
    ui.add_space(4.);
    ui.horizontal_wrapped(|ui| {
        widgets::glyph(ui, "key-filled", p.violet_light, 19.);
        ui.label(egui::RichText::new(tr!("tt-opt-activate")).strong().size(15.).color(p.ink));
    });
    ui.add(egui::Label::new(egui::RichText::new(tr!("tt-license-guide")).color(p.muted).size(12.)).wrap());
    let enabled = !s.pending && std::env::var_os("AURORA_DEMO").is_none();
    ui.add_enabled_ui(enabled, |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut s.code)
                .password(true)
                .hint_text(tr!("tt-license-code"))
                .char_limit(64)
                .margin(egui::Margin::symmetric(10, 8))
                .desired_width(ui.available_width()),
        );
        ui.horizontal_wrapped(|ui| {
            let ok = s.code.trim().len() == 48 && s.code.trim().bytes().all(|b| b.is_ascii_hexdigit());
            ui.add_enabled_ui(ok, |ui| {
                if widgets::action_button(
                    ui,
                    p,
                    "key-filled",
                    tr!("common-activate"),
                    widgets::ActionKind::Primary,
                    egui::vec2(0., 30.),
                )
                .clicked()
                {
                    let code = std::mem::take(&mut s.code);
                    launch(&mut s, code.trim().to_ascii_lowercase());
                }
            });
            if widgets::action_button(
                ui,
                p,
                "refresh",
                tr!("area-search-refresh"),
                widgets::ActionKind::Flat,
                egui::vec2(0., 30.),
            )
            .clicked()
            {
                launch(&mut s, String::new());
            }
        });
    });
}
#[test]
fn only_fresh_active_dev_grants_dev_tools() {
    let mut s = State {
        info: License {
            state: "active".into(),
            plan: "DEV".into(),
            ..Default::default()
        },
        checked: Some(Instant::now()),
        ..Default::default()
    };
    assert!(valid(&s));
    s.info.plan = "BETA".into();
    assert!(!valid(&s));
    s.info.plan = "DEV".into();
    s.info.state = "revoked".into();
    assert!(!valid(&s));
    s.info.state = "active".into();
    s.checked = None;
    assert!(!valid(&s));
}

/// The gateway bills Unicode scalar values in blocks of 500.
pub(crate) fn credits(text: &str) -> usize {
    text.chars().count().div_ceil(500)
}
#[test]
fn translation_credit_boundaries() {
    for (n, expected) in [(0, 0), (1, 1), (500, 1), (501, 2), (1000, 2), (1001, 3)] {
        assert_eq!(credits(&"界".repeat(n)), expected);
    }
}

#[derive(Default, Debug, Clone)]
pub(crate) struct Setup {
    replay: Option<bool>,
    initialized: bool,
    step: u8,
    chat: bool,
    bio: bool,
    context: bool,
    preview: bool,
}

impl Setup {
    /// An empty directory beside this installation requests a single walkthrough.
    /// Removing it atomically lets only one real login window consume the request.
    pub(crate) fn replay_requested(&mut self) -> bool {
        *self.replay.get_or_insert_with(|| {
            std::env::var_os("AURORA_DEMO").is_none()
                && std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(|dir| dir.join(".tt-welcome-once")))
                    .is_some_and(|path| std::fs::remove_dir(path).is_ok())
        })
    }

    pub(crate) fn show(&mut self, ctx: &egui::Context, p: &Palette, settings: &mut crate::settings::Settings) {
        if !self.initialized {
            self.initialized = true;
            if std::env::var_os("AURORA_DEMO").is_some()
                && matches!(std::env::var("AURORA_DEMO_LOGIN").as_deref(), Ok("setup" | "setup-license"))
            {
                self.chat = true;
                self.bio = true;
                self.context = true;
                if std::env::var("AURORA_DEMO_LOGIN").as_deref() == Ok("setup-license") {
                    self.step = 1;
                }
            }
        }
        let mut finish = None;
        let _ = widgets::Modal::new(egui::Id::unique("tt_first_run"))
            .login_surface(p)
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 70.).clamp(170., 520.));
                ui.spacing_mut().item_spacing.y = 10.;
                ui.horizontal_wrapped(|ui| {
                    widgets::glyph(
                        ui,
                        if self.step == 0 { "messages-filled" } else { "key-filled" },
                        p.violet_light,
                        25.,
                    );
                    ui.heading(if self.step == 0 {
                        tr!("tt-start-welcome")
                    } else {
                        tr!("tt-license-title")
                    });
                    ui.colored_label(p.muted, format!("{} / 2", self.step + 1));
                });
                crate::ui::scroll_area::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 180.).max(95.))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if self.step == 0 {
                            ui.add(egui::Label::new(egui::RichText::new(tr!("tt-start-choice")).color(p.ink)).wrap());
                            ui.add_space(3.);
                            widgets::divider(ui, p);
                            ui.horizontal_wrapped(|ui| {
                                widgets::glyph(ui, "shield-lock-filled", p.violet_light, 18.);
                                if ui.link(tr!("ui-options-privacy")).clicked() {
                                    let path = match aurora_i18n::language() {
                                        "en" | "en-AU" | "en-GB" => String::new(),
                                        lang => format!("{lang}/"),
                                    };
                                    ctx.open_url(egui::OpenUrl::new_tab(format!("https://ttplus.download/{path}privacy/")));
                                }
                            });
                            ui.add(egui::Label::new(egui::RichText::new(tr!("tt-start-data")).size(13.).color(p.muted)).wrap());
                            widgets::divider(ui, p);
                            ui.horizontal_wrapped(|ui| {
                                widgets::glyph(ui, "messages-filled", p.violet_light, 18.);
                                ui.strong(tr!("tt-options-name"));
                            });
                            widgets::switch_labeled(ui, p, &mut self.chat, tr!("tt-opt-chat"));
                            widgets::switch_labeled(ui, p, &mut self.bio, tr!("ui-profile-aurora-bio-translate"));
                            if self.chat {
                                widgets::switch_labeled(ui, p, &mut self.context, tr!("tt-opt-context"));
                                ui.horizontal(|ui| {
                                    ui.add_space(36.);
                                    ui.add(egui::Label::new(egui::RichText::new(tr!("tt-opt-context-h")).size(12.).color(p.muted)).wrap());
                                });
                                widgets::switch_labeled(ui, p, &mut self.preview, tr!("translator-preview"));
                                ui.add_space(3.);
                                ui.horizontal_top(|ui| {
                                    widgets::glyph(ui, "info-circle-filled", p.violet_light, 17.);
                                    ui.add(egui::Label::new(egui::RichText::new(tr!("tt-start-how")).size(13.).color(p.muted)).wrap());
                                });
                            }
                        } else {
                            panel(ui, p);
                        }
                    });
                widgets::divider(ui, p);
                ui.horizontal_wrapped(|ui| {
                    if self.step == 0 {
                        if ui.button(tr!("tt-start-skip")).clicked() {
                            finish = Some(false);
                        }
                        if (self.chat || self.bio)
                            && widgets::primary_button_sized(ui, p, tr!("common-next"), egui::vec2(136., 32.)).clicked()
                        {
                            self.step = 1;
                        }
                    } else {
                        ui.add_enabled_ui(!state().pending, |ui| {
                            if ui.button(tr!("common-back")).clicked() {
                                self.step = 0;
                            }
                            if widgets::primary_button_sized(ui, p, tr!("tt-start-finish"), egui::vec2(212., 32.)).clicked() {
                                finish = Some(true);
                            }
                        });
                    }
                });
            });
        if let Some(enabled) = finish {
            settings.tt_chat = enabled && self.chat;
            settings.tt_bio = enabled && self.bio;
            settings.tt_preview = settings.tt_chat && self.preview;
            settings.tt_context = settings.tt_chat && self.context;
            self.replay = Some(false);
            settings.tt_setup_done = true;
            state().code.clear();
            if std::env::var_os("AURORA_DEMO").is_none() {
                settings.save();
            }
        }
    }
}

pub(crate) fn warning() -> Option<&'static str> {
    let s = state();
    let l = &s.info;
    match l.state.as_str() {
        "empty" | "expired" => Some(status(&l.state)),
        "active" if l.plan != "DEV" => {
            if l.remaining.zip(l.quota).is_some_and(|(left, q)| left <= q / 5) {
                Some(tr!("tt-license-low"))
            } else if l.expires.is_some_and(|t| t <= chrono::Utc::now().timestamp() + 259200) {
                Some(tr!("tt-license-soon"))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Report each threshold once, including simultaneous quota and expiry warnings.
pub(crate) fn new_warnings() -> Vec<String> {
    let mut s = state();
    let l = &s.info;
    if !matches!(l.state.as_str(), "active" | "empty" | "expired") {
        return Vec::new();
    }
    let low = l.remaining.zip(l.quota).map_or(0, |(left, total)| credit_flags(left, total));
    let soon = l.expires.is_some_and(|t| t <= chrono::Utc::now().timestamp() + 259200);
    let flags = match l.state.as_str() {
        "expired" => 8,
        "empty" => 4,
        _ if l.plan == "DEV" => 0,
        _ => low | (u8::from(soon) << 1),
    };
    let fresh = flags & !s.notified;
    s.notified = flags;
    drop(s);
    let mut warnings = Vec::new();
    if let Some((_, percent)) = [(32, 5), (16, 10), (1, 20)].into_iter().find(|&(bit, _)| fresh & bit != 0) {
        warnings.push(format!("{} · ≤ {percent}%", tr!("tt-license-low")));
    }
    if fresh & 2 != 0 {
        warnings.push(tr!("tt-license-soon").to_string());
    }
    if fresh & 4 != 0 {
        warnings.push(tr!("tt-license-empty").to_string());
    }
    if fresh & 8 != 0 {
        warnings.push(tr!("tt-license-expired").to_string());
    }
    warnings
}

fn credit_flags(left: i64, total: i64) -> u8 {
    if total <= 0 {
        return 0;
    }
    u8::from(left <= total / 5) | (u8::from(left <= total / 10) << 4) | (u8::from(left <= total / 20) << 5)
}

#[test]
fn quota_thresholds() {
    assert_eq!([101, 100, 50, 25].map(|n| credit_flags(n, 500)), [0, 1, 17, 49]);
    assert_eq!(credit_flags(0, 0), 0);
}

#[cfg(test)]
mod user_id_tests {
    #[test]
    fn only_display_support_ids() {
        assert!(super::valid_user_id("TT-0123-4567"));
        for bad in ["TT-1234", "TT-1234-5678&extra", "TT-ABCD-1234", "TT-1234x5678", ""] {
            assert!(!super::valid_user_id(bad));
        }
    }
}

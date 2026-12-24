//! Private AuroraTT diagnostics. Opening the panel never sends an API request.

use super::{ChatUi, TranslationHealth};
use crate::theme::Palette;
use crate::ui::widgets::{self, Floater};
use aurora_i18n::tr;

fn glyph(ui: &mut egui::Ui, name: &str, tint: egui::Color32) {
    if let Some(texture) = crate::ui::icons::global(name) {
        ui.add(egui::Image::new((texture.id(), egui::Vec2::splat(17.0))).tint(tint));
    }
}

fn money(cost: f64) -> String {
    format!("€{}", aurora_i18n::number(cost, 6))
}
fn amount(c: &crate::translation_usage::Counts) -> String {
    if c.calls() == 0 {
        return "—".into();
    }
    format!("{}{}", money(c.cost()), if c.partial() { "*" } else { "" })
}

pub(super) const WINDOW: &str = "translator_health_usage";

pub(super) fn show(ctx: &egui::Context, p: &Palette, st: &mut ChatUi) {
    #[cfg(feature = "auroratt-activation")]
    let dev = crate::ui::license::dev();
    #[cfg(not(feature = "auroratt-activation"))]
    let dev = cfg!(feature = "auroratt-developer");
    show_for_role(ctx, p, st, dev)
}

fn show_for_role(ctx: &egui::Context, p: &Palette, st: &mut ChatUi, dev: bool) {
    let mut open = st.translation_panel_open;
    if !open {
        return;
    }
    let mut window = Floater::new(WINDOW, tr!("tt-status"), egui::pos2(360.0, 120.0), egui::vec2(490.0, 550.0));
    window.min_size = egui::vec2(340.0, 300.0);
    window.show(ctx, p, &mut open, |ui| {
        let labels = [
            (tr!("tt-activity"), true),
            (tr!("ui-chat-translation-diagnostics"), true),
            (if dev { tr!("tt-developer") } else { tr!("tt-license-title") }, true),
            (tr!("tt-license-title"), true),
        ];
        let n = 2 + usize::from(dev) + usize::from(cfg!(feature = "auroratt-activation"));
        if st.translation_page >= n {
            st.translation_page = n - 1;
        }
        widgets::wrapping_tabs(ui, p, &mut st.translation_page, &labels[..n]);
        ui.add_space(8.0);
        crate::ui::scroll_area::ScrollArea::vertical()
            .id_salt(("translator-page", st.translation_page))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                #[cfg(feature = "auroratt-activation")]
                if st.translation_page == n - 1 {
                    crate::ui::license::panel(ui, p);
                    return;
                }
                #[cfg(feature = "auroratt-activation")]
                if !dev {
                    if st.translation_page == 1 {
                        diagnostics(ui, p, st)
                    } else {
                        activity(ui, p, st)
                    }
                    return;
                }
                let (status, color) = match st.translation_health {
                    TranslationHealth::Unchecked => (aurora_i18n::tr!("translator-available"), p.success),
                    TranslationHealth::MissingCompanion => (aurora_i18n::tr!("translator-check-missing"), p.danger),
                    TranslationHealth::Checking => (aurora_i18n::tr!("translator-check-running"), p.violet_light),
                    TranslationHealth::Ready => (aurora_i18n::tr!("translator-available"), p.success),
                    TranslationHealth::Failed(error) => (error.label(), p.danger),
                };
                ui.horizontal_wrapped(|ui| {
                    glyph(
                        ui,
                        match st.translation_health {
                            TranslationHealth::Ready => "circle-check-filled",
                            TranslationHealth::Failed(_) => "alert-triangle-filled",
                            _ => "heart-rate-monitor",
                        },
                        color,
                    );
                    ui.label(egui::RichText::new(status).strong().color(color));
                });
                let held: Vec<_> = st
                    .failed_outgoing
                    .iter()
                    .flat_map(|(to, failures)| failures.iter().filter(|f| !f.pending).map(|f| (*to, f.id)))
                    .collect();
                for (to, id) in held {
                    if ui
                        .button(aurora_i18n::tr!("translator-held-entry", number = id.to_string()))
                        .clicked()
                    {
                        st.translation_recovery = Some((to, id));
                    }
                }
                if st.demo_translator {
                    ui.label(egui::RichText::new(aurora_i18n::tr!("translator-demo-notice")).color(p.warn));
                }
                if !cfg!(feature = "auroratt-activation") || st.demo_translator {
                    ui.colored_label(p.muted, tr!("tt-check"));
                    let checking = matches!(st.translation_health, TranslationHealth::Checking);
                    ui.add_enabled_ui(!checking, |ui| {
                        if widgets::action_button(
                            ui,
                            p,
                            "heart-rate-monitor",
                            aurora_i18n::tr!("translator-check-button"),
                            widgets::ActionKind::Primary,
                            egui::vec2(220.0, 30.0),
                        )
                        .clicked()
                        {
                            st.translation_check_requested = true;
                            st.translation_health = TranslationHealth::Checking;
                        }
                    });
                    if checking {
                        ui.spinner();
                    }
                    ui.add_space(8.0);
                }
                match st.translation_page {
                    1 => diagnostics(ui, p, st),
                    2 if dev => developer(ui, p, st),
                    _ => activity(ui, p, st),
                }
            });
    });
    st.translation_panel_open = open;
    if !open {
        st.translation_page = 0;
    }
}

fn int(n: u64) -> String {
    aurora_i18n::integer(n.min(i64::MAX as u64) as i64)
}
fn activity(ui: &mut egui::Ui, p: &Palette, st: &ChatUi) {
    let h = &st.translation_usage;
    if h.failed {
        ui.colored_label(p.warn, tr!("translator-history-failed"));
    }
    if !h.ready {
        ui.label(tr!("translator-history-loading"));
        return;
    }
    let now = chrono::Local::now().date_naive();
    let (today, _, _) = h.period(now);
    ui.add_space(8.0);
    ui.strong(tr!("ui-chat-today"));
    ui.add_space(5.0);
    ui.columns(3, |columns| {
        for (col, (icon, title, count, color)) in columns.iter_mut().zip([
            ("messages-filled", tr!("tt-total"), today.incoming + today.outgoing, p.violet_light),
            ("square-arrow-down-filled", tr!("tt-received"), today.incoming, p.teal),
            ("send-filled", tr!("tt-sent"), today.outgoing, p.ink),
        ]) {
            col.horizontal(|ui| {
                glyph(ui, icon, color);
                ui.label(egui::RichText::new(int(count)).size(23.0).strong().color(color));
            });
            col.colored_label(p.muted, title);
        }
    });
    ui.add_space(10.0);
    let d = st.translation_diagnostics;
    ui.horizontal(|ui| {
        glyph(ui, "clock-filled", p.violet_light);
        ui.strong(tr!("translator-session-title"));
    });
    let speed = if d.average_ms == 0 {
        "—".to_owned()
    } else {
        format!("{} s", aurora_i18n::number(d.average_ms as f64 / 1000., 2))
    };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(p.muted, tr!("tt-response"));
        ui.strong(speed);
        ui.add_space(12.0);
        ui.colored_label(p.muted, tr!("tt-errors"));
        ui.colored_label(if d.errors == 0 { p.teal } else { p.warn }, int(d.errors));
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        glyph(ui, "chart-line", p.violet_light);
        ui.strong(tr!("tt-recent"));
    });
    let days = std::array::from_fn::<_, 7, _>(|i| {
        let date = now - chrono::Duration::days(i as i64);
        let key = date.to_string();
        let count = h.rows.iter().find(|(d, _)| d == &key).map_or(0, |(_, n)| n.incoming + n.outgoing);
        (date, count)
    });
    let max = days.iter().map(|d| d.1).max().unwrap_or(0).max(1);
    for (date, n) in days {
        ui.horizontal(|ui| {
            let label = crate::ui::people::encounters::day(date);
            ui.add_sized(
                [108.0, 22.0],
                egui::Label::new(egui::RichText::new(label).color(p.muted)).truncate(),
            );
            let w = (ui.available_width() - 68.0).max(24.0);
            let (r, _) = ui.allocate_exact_size(egui::vec2(w, 7.0), egui::Sense::hover());
            let radius = ui.visuals().widgets.inactive.corner_radius;
            ui.painter().rect_filled(r, radius, p.raised);
            if n > 0 {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(r.min, egui::vec2(w * n as f32 / max as f32, 7.0)),
                    radius,
                    if date == now { p.teal } else { p.violet },
                );
            }
            ui.strong(int(n));
        });
    }
}
fn diagnostics(ui: &mut egui::Ui, p: &Palette, st: &ChatUi) {
    let d = st.translation_diagnostics;
    ui.horizontal(|ui| {
        glyph(ui, "clock-filled", p.violet_light);
        ui.strong(tr!("translator-session-title"));
    });
    for (icon, label, data) in [
        ("square-arrow-down-filled", tr!("tt-received"), d.incoming),
        ("send-filled", tr!("tt-sent"), d.outgoing),
    ] {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            glyph(ui, icon, p.violet_light);
            ui.colored_label(p.violet_light, label);
        });
        for (name, value) in [
            (tr!("tt-total"), int(data.completed)),
            (
                tr!("tt-response"),
                data.average_ms
                    .map_or_else(|| "—".into(), |ms| format!("{} s", aurora_i18n::number(ms as f64 / 1000., 2))),
            ),
            (tr!("tt-errors"), int(data.errors)),
            (tr!("tt-retry"), int(data.quality_retries + data.network_retries)),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.muted, name);
                ui.strong(value);
            });
        }
    }
    if let Some((unix, category)) = d.last_error
        && let Some(at) = chrono::DateTime::from_timestamp(unix as i64, 0)
    {
        ui.colored_label(
            p.warn,
            tr!(
                "ui-chat-translation-last-error",
                time = at.with_timezone(&chrono::Local).format("%H:%M").to_string(),
                category = category.label()
            ),
        );
    }
}
fn developer(ui: &mut egui::Ui, p: &Palette, st: &ChatUi) {
    use std::sync::atomic::Ordering;
    let mut enabled = super::LOG_MESSAGES.load(Ordering::Relaxed);
    if widgets::checkbox(ui, p, &mut enabled, tr!("tt-record")).changed() && !st.demo_translator {
        super::LOG_MESSAGES.store(enabled, Ordering::Relaxed);
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr!("tt-logs")).clicked() {
            crate::logging::open_logs_dir();
        }
        if ui.button(tr!("tt-export")).clicked() {
            let mut rows = String::from("date,in,out,profiles,checks,errors,input,output,cached,thought\n");
            for (day, c) in st.translation_usage.rows.iter() {
                if chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok() {
                    rows.push_str(&format!(
                        "{day},{},{},{},{},{},{},{},{},{}\n",
                        c.incoming, c.outgoing, c.profiles, c.checks, c.errors, c.input, c.output, c.cached, c.thought
                    ));
                }
            }
            ui.ctx().copy_text(rows);
            ui.data_mut(|d| d.insert_temp(egui::Id::unique("tt-copied"), true));
        }
        if ui.data(|d| d.get_temp::<bool>(egui::Id::unique("tt-copied")).unwrap_or_default()) {
            ui.label(tr!("tt-copied"));
        }
    });
    widgets::collapsing(ui, p, "tt-pairs", tr!("tt-pairs"), false, |ui| {
        let pairs = super::PAIR_METRICS.lock().map(|v| v.clone()).unwrap_or_default();
        if pairs.is_empty() {
            ui.label(tr!("translator-history-empty"));
        }
        for ((a, b), [count, ms, errors, retries]) in pairs {
            ui.label(format!(
                "{a} → {b} · {} {} · {} ms · {} {} · {} {}",
                tr!("tt-calls"),
                int(count),
                int(ms / count.max(1)),
                tr!("tt-errors"),
                int(errors),
                tr!("tt-retry"),
                int(retries)
            ));
        }
    });
    widgets::collapsing(ui, p, "tt-details", tr!("ui-chat-translation-details"), false, |ui| {
        super::diagnostics_detail(ui, p, st.translation_diagnostics)
    });
    ui.label(
        egui::RichText::new(aurora_i18n::tr!("translator-check-configure"))
            .small()
            .color(p.muted),
    );
    widgets::divider(ui, p);
    ui.label(egui::RichText::new(aurora_i18n::tr!("translator-session-title")).strong());
    let d = st.translation_diagnostics;
    ui.label(aurora_i18n::tr!(
        "translator-session-completed",
        incoming = d.incoming.latency_samples.to_string(),
        outgoing = d.outgoing.latency_samples.to_string(),
    ));
    ui.label(aurora_i18n::tr!(
        "translator-session-calls",
        calls = d.successful_calls.to_string(),
        checks = d.check_calls.to_string(),
    ));
    ui.label(aurora_i18n::tr!(
        "translator-session-savings",
        cache = d.cache_hits.to_string(),
        bypass = d.bypass_skips.to_string(),
        language = d.language_skips.to_string(),
    ));
    ui.label(aurora_i18n::tr!(
        "translator-session-tokens",
        input = d.input_tokens.to_string(),
        output = d.output_tokens.to_string(),
        thought = d.thought_tokens.to_string(),
        cached = d.cached_tokens.to_string(),
    ));
    ui.label(aurora_i18n::tr!(
        "translator-session-estimated",
        saved = d.estimated_tokens_saved.to_string()
    ));
    ui.label(aurora_i18n::tr!(
        "translator-session-time",
        ms = d.average_ms.to_string(),
        errors = d.errors.to_string(),
        retries = d.retries.to_string(),
    ));
    ui.label(
        egui::RichText::new(aurora_i18n::tr!("translator-session-scope"))
            .small()
            .color(p.muted),
    );
    if st.translation_usage.ready {
        widgets::collapsing(ui, p, "translator_prices", aurora_i18n::tr!("translator-cost-title"), true, |ui| {
            let now = chrono::Local::now().date_naive();
            let (today, month, forecast) = st.translation_usage.period(now);
            let session = &st.translation_usage.session;
            ui.label(aurora_i18n::tr!(
                "translator-cost-summary",
                session = amount(session),
                today = amount(&today),
                month = amount(&month)
            ));
            ui.label(aurora_i18n::tr!(
                "translator-cost-month",
                mean = month.mean().map_or_else(|| "—".into(), money),
                saved = if month.calls() > 0 { money(month.saved()) } else { "—".into() },
                forecast = if month.partial() || month.calls() == 0 || st.translation_usage.failed {
                    "—".into()
                } else {
                    money(forecast)
                }
            ));
            for (i, name) in ["Flash-Lite", "Flash"].iter().enumerate() {
                let m = &month.models[i];
                ui.label(format!(
                    "{name}  × {}   ·   {}",
                    m.calls,
                    if m.calls == 0 { "—".into() } else { money(m.euros(i)) }
                ));
            }
            if session.partial() || month.partial() {
                ui.colored_label(p.amber, aurora_i18n::tr!("translator-cost-partial"));
            }
            ui.label(
                egui::RichText::new(aurora_i18n::tr!("translator-cost-scope"))
                    .small()
                    .color(p.muted),
            );
        });
    }
    if ui.button(aurora_i18n::tr!("translator-studio-button")).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://aistudio.google.com/usage"));
    }
    widgets::divider(ui, p);
    ui.label(egui::RichText::new(aurora_i18n::tr!("translator-history-title")).strong());
    ui.label(aurora_i18n::tr!("translator-history-scope"));
    let history = st.translation_usage.clone();
    if history.failed {
        ui.colored_label(p.warn, aurora_i18n::tr!("translator-history-failed"));
    }
    if !history.ready {
        ui.label(aurora_i18n::tr!("translator-history-loading"));
    } else if history.rows.is_empty() {
        ui.label(aurora_i18n::tr!("translator-history-empty"));
    }
    for (date, counts) in history.rows.iter() {
        widgets::collapsing(
            ui,
            p,
            ("translator_usage_day", date),
            format!(
                "{}   ·   {}",
                chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                    .map(crate::ui::people::encounters::day)
                    .unwrap_or_else(|_| date.clone()),
                amount(counts)
            ),
            history.rows.first().is_some_and(|(first, _)| first == date),
            |ui| {
                ui.label(aurora_i18n::tr!(
                    "translator-history-counts",
                    incoming = counts.incoming.to_string(),
                    outgoing = counts.outgoing.to_string(),
                    profiles = counts.profiles.to_string(),
                    checks = counts.checks.to_string(),
                    errors = counts.errors.to_string()
                ));
                ui.label(aurora_i18n::tr!(
                    "translator-session-tokens",
                    input = counts.input.to_string(),
                    output = counts.output.to_string(),
                    thought = counts.thought.to_string(),
                    cached = counts.cached.to_string()
                ));
            },
        );
    }
}

/// Originals remain in memory until one explicit action consumes their stable id.
/// No restoration to the composer and no implicit send when the modal closes.
pub(super) fn preview(ctx: &egui::Context, p: &Palette, st: &mut ChatUi, name: &str) {
    let Some(item) = st.translation_previews.front_mut() else { return };
    if st.approved_preview.is_some() {
        return;
    }
    let mut send = false;
    let mut cancel = false;
    widgets::Modal::new(egui::Id::unique("translator_preview")).show(ctx, |ui| {
        ui.set_max_width(440.0_f32.min(ctx.content_rect().width() * 0.85));
        ui.heading(aurora_i18n::tr!("translator-preview"));
        ui.label(aurora_i18n::tr!("translator-held-recipient", name = name));
        crate::ui::scroll_area::ScrollArea::vertical()
            .max_height(ctx.content_rect().height() * 0.48)
            .show(ui, |ui| {
                ui.label(&item.original);
                if let Some(reason) = super::translation_warning(&item.original, &item.text, item.recovered) {
                    ui.colored_label(p.amber, reason);
                }
                ui.add(
                    egui::TextEdit::multiline(&mut item.text)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            });
        ui.horizontal_wrapped(|ui| {
            send = widgets::primary_button_sized(ui, p, aurora_i18n::tr!("common-send"), egui::vec2(110.0, 28.0)).clicked()
                && !item.text.trim().is_empty();
            cancel = ui.button(aurora_i18n::tr!("common-cancel")).clicked();
        });
    });
    if send {
        st.approved_preview = st.translation_previews.pop_front();
    } else if cancel {
        st.translation_previews.pop_front();
    }
}

pub(super) fn recovery(ctx: &egui::Context, p: &Palette, st: &mut ChatUi, actions: &mut Vec<super::ConvAction>) {
    let Some((to, id)) = st.translation_recovery else { return };
    let Some(failed) = st
        .failed_outgoing
        .get(&to)
        .and_then(|fs| fs.iter().find(|f| f.id == id && !f.pending))
    else {
        st.translation_recovery = None;
        st.translation_original_confirm = false;
        return;
    };
    let text = failed.text.clone();
    let problem = failed.problem;
    let recipient = st.translation_recovery_name.clone();
    let mut open = true;
    let mut close = false;
    let window = Floater::new(
        "translator_held_message",
        aurora_i18n::tr!("translator-held-title"),
        egui::pos2(390.0, 180.0),
        egui::vec2(440.0, 280.0),
    );
    window.show(ctx, p, &mut open, |ui| {
        ui.colored_label(p.warn, aurora_i18n::tr!("translator-held-explanation"));
        ui.label(problem.text());
        ui.label(aurora_i18n::tr!("translator-held-recipient", name = recipient.as_str()));
        crate::ui::scroll_area::ScrollArea::vertical()
            .id_salt("held_original_preview")
            .max_height(140.0)
            .show(ui, |ui| {
                ui.label(&text);
            });
        ui.horizontal_wrapped(|ui| {
            if widgets::action_button(
                ui,
                p,
                "refresh",
                aurora_i18n::tr!("translator-held-retry"),
                widgets::ActionKind::Primary,
                egui::vec2(0.0, 28.0),
            )
            .clicked()
            {
                actions.push(super::ConvAction::RetrySend { to, id });
                close = true;
            }
            if widgets::action_button(
                ui,
                p,
                "send-filled",
                aurora_i18n::tr!("translator-held-original"),
                widgets::ActionKind::Caution,
                egui::vec2(0.0, 28.0),
            )
            .clicked()
            {
                st.translation_original_confirm = true;
            }
        });
    });
    if st.translation_original_confirm {
        let response = widgets::Modal::new(egui::Id::unique("translator_original_confirm")).show(ctx, |ui| {
            ui.heading(aurora_i18n::tr!("translator-held-original"));
            ui.label(aurora_i18n::tr!("translator-original-confirm"));
            ui.label(aurora_i18n::tr!("translator-held-recipient", name = recipient.as_str()));
            crate::ui::scroll_area::ScrollArea::vertical()
                .id_salt("confirm_original_preview")
                .max_height(140.0)
                .show(ui, |ui| {
                    ui.label(&text);
                });
            ui.horizontal_wrapped(|ui| {
                if widgets::action_button(
                    ui,
                    p,
                    "send-filled",
                    aurora_i18n::tr!("translator-original-send-confirm"),
                    widgets::ActionKind::Caution,
                    egui::vec2(0.0, 28.0),
                )
                .clicked()
                {
                    actions.push(super::ConvAction::SendOriginal { to, id });
                    close = true;
                    st.translation_original_confirm = false;
                }
                if ui.button(aurora_i18n::tr!("common-cancel")).clicked() {
                    st.translation_original_confirm = false;
                }
            });
        });
        if response.should_close() {
            st.translation_original_confirm = false;
        }
    }
    if !open || close {
        st.translation_recovery = None;
        st.translation_original_confirm = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::widgets::elide_tests::Frames;

    fn click(frames: &mut Frames, pos: egui::Pos2, mut draw: impl FnMut(&mut egui::Ui)) {
        frames.run(vec![egui::Event::PointerMoved(pos)], &mut draw);
        for pressed in [true, false] {
            frames.run(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                &mut draw,
            );
        }
    }

    #[test]
    fn translator_checkbox_toggles_from_the_label_in_both_directions() {
        let mut frames = Frames::new();
        let p = crate::theme::Theme::default().palette();
        let mut active = false;
        for expected in [true, false] {
            let mut draw = |ui: &mut egui::Ui| {
                crate::ui::menu::boxed_toggle(ui, &p, "eye-filled", aurora_i18n::tr!("translator-preview"), &mut active);
            };
            let mut texts = Vec::new();
            for _ in 0..4 {
                texts = frames.run(Vec::new(), &mut draw);
            }
            let at = texts
                .iter()
                .find(|t| t.source == aurora_i18n::tr!("translator-preview"))
                .expect("preview label")
                .rect
                .center();
            click(&mut frames, at, &mut draw);
            assert_eq!(active, expected);
        }
    }

    #[test]
    fn status_button_opens_the_panel_without_requesting_the_service() {
        let mut frames = Frames::new();
        let p = crate::theme::Theme::default().palette();
        let mut st = ChatUi::default();
        let mut texts = Vec::new();
        for _ in 0..4 {
            texts = frames.run(Vec::new(), |ui| {
                super::super::translator_control(ui, &p, &mut st, uuid::Uuid::nil(), false, false);
            });
        }
        let pos = texts
            .iter()
            .find(|t| t.source == aurora_i18n::tr!("translator-status-button"))
            .expect("direct status button")
            .rect
            .center();
        click(&mut frames, pos, |ui| {
            super::super::translator_control(ui, &p, &mut st, uuid::Uuid::nil(), false, false);
        });
        assert!(st.translation_panel_open);
        assert!(!st.take_translation_check());
    }

    #[test]
    fn every_translation_language_has_a_local_flag() {
        let ctx = egui::Context::default();
        for language in super::super::TranslationLanguage::ALL {
            assert!(
                crate::ui::emoji::language_flag(&ctx, language.code()).is_some(),
                "{}",
                language.code()
            );
        }
    }

    #[test]
    fn both_language_menus_offer_european_choices_without_starting_a_service_check() {
        use super::super::TranslationLanguage;
        let p = crate::theme::Theme::default().palette();
        for source in [true, false] {
            let mut frames = Frames::new();
            frames.screen_size = egui::vec2(1280.0, 1200.0);
            let mut st = ChatUi::default();
            let session = uuid::Uuid::from_u128(42);
            let mut draw = |ui: &mut egui::Ui| {
                super::super::translator_control(ui, &p, &mut st, session, false, false);
            };
            let mut texts = Vec::new();
            for _ in 0..4 {
                texts = frames.run(Vec::new(), &mut draw);
            }
            let pair = texts
                .iter()
                .find(|text| text.source == "IT ↔ EN")
                .expect("language pair")
                .rect
                .center();
            click(&mut frames, pair, &mut draw);
            texts = frames.run(Vec::new(), &mut draw);
            assert!(
                texts
                    .iter()
                    .all(|text| text.source != aurora_i18n::tr!("ui-chat-translation-diagnostics"))
            );
            assert!(texts.iter().any(|text| text.source == aurora_i18n::tr!("tt-activity")));
            let heading = if source {
                aurora_i18n::tr!("ui-chat-translation-my-language")
            } else {
                aurora_i18n::tr!("ui-chat-translation-contact-language")
            };
            let at = texts
                .iter()
                .find(|text| text.source == heading)
                .expect("language submenu")
                .rect
                .center();
            for _ in 0..30 {
                texts = frames.run(vec![egui::Event::PointerMoved(at)], &mut draw);
            }
            let mut seen: std::collections::BTreeSet<_> = texts.iter().map(|text| text.source.clone()).collect();
            let inside = texts
                .iter()
                .find(|text| text.source == TranslationLanguage::Bulgarian.label())
                .expect("top of language list")
                .rect
                .center();
            for frame in 0..40 {
                let mut events = vec![egui::Event::PointerMoved(inside)];
                if frame == 0 {
                    events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -1200.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Default::default(),
                    });
                }
                texts = frames.run(events, &mut draw);
                seen.extend(texts.iter().map(|text| text.source.clone()));
            }
            for language in TranslationLanguage::ALL {
                assert!(seen.contains(language.label()), "missing {}", language.code());
            }
            let choice = texts
                .iter()
                .find(|text| text.source == TranslationLanguage::Swedish.label())
                .expect("scrolled Swedish choice")
                .rect
                .center();
            click(&mut frames, choice, &mut draw);
            let config = &st.translations[&session];
            assert_eq!(
                if source { config.source_language } else { config.language },
                TranslationLanguage::Swedish
            );
            assert!(!st.take_translation_check(), "choosing a language is not a service probe");
        }
    }

    #[test]
    fn a_short_language_picker_scrolls_to_and_selects_the_last_choice() {
        use super::super::TranslationLanguage;
        let p = crate::theme::Theme::default().palette();
        let mut frames = Frames::new();
        frames.screen_size = egui::vec2(900.0, 360.0);
        let mut selected = TranslationLanguage::English;
        let mut draw = |ui: &mut egui::Ui| {
            super::super::translation_language_menu(ui, &p, &mut selected, None);
        };
        let mut texts = Vec::new();
        for frame in 0..30 {
            let events = if frame == 5 {
                vec![
                    egui::Event::PointerMoved(egui::pos2(160.0, 150.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -1200.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Default::default(),
                    },
                ]
            } else {
                Vec::new()
            };
            texts = frames.run(events, &mut draw);
        }
        let last = texts
            .iter()
            .find(|text| text.source == TranslationLanguage::Turkish.label())
            .expect("last alphabetic choice reached");
        assert!(last.rect.top() >= 0.0 && last.rect.bottom() <= frames.screen_size.y);
        click(&mut frames, last.rect.center(), &mut draw);
        assert_eq!(selected, TranslationLanguage::Turkish);
    }

    #[test]
    fn preview_requires_a_click_and_keeps_each_recipient() {
        let mut frames = Frames::new();
        let p = crate::theme::Theme::default().palette();
        let mut st = ChatUi::default();
        for n in 1..=2 {
            st.queue_preview(super::super::TranslationPreview {
                recovered: false,
                to: uuid::Uuid::from_u128(n),
                original: "ciao".into(),
                text: "hello".into(),
            });
        }
        for (n, key) in [(1, aurora_i18n::tr!("common-send")), (2, aurora_i18n::tr!("common-cancel"))] {
            let item = st.translation_previews.front_mut().unwrap();
            assert_eq!(item.to, uuid::Uuid::from_u128(n));
            item.text = "hey".into();
            let mut draw = |ui: &mut egui::Ui| preview(ui.ctx(), &p, &mut st, "Demo");
            let mut texts = Vec::new();
            for _ in 0..8 {
                texts = frames.run(Vec::new(), &mut draw);
            }
            let pos = texts.iter().find(|t| t.source == key).unwrap().rect.center();
            click(&mut frames, pos, &mut draw);
            if n == 1 {
                let sent = st.take_approved_preview().unwrap();
                assert_eq!(sent.to, uuid::Uuid::from_u128(1));
                assert_eq!(sent.text, "hey");
            }
            assert!(st.take_approved_preview().is_none());
        }
        assert!(st.translation_previews.is_empty());
    }

    #[test]
    fn sending_a_held_original_requires_a_separate_explicit_confirmation() {
        let mut frames = Frames::new();
        let p = crate::theme::Theme::default().palette();
        let mut st = ChatUi::default();
        st.translation_outgoing_failed(
            uuid::Uuid::nil(),
            "Synthetic original".into(),
            None,
            super::super::TranslationProblem::Network,
        );
        let mut actions = Vec::new();
        let mut texts = Vec::new();
        for _ in 0..4 {
            texts = frames.run(Vec::new(), |ui| recovery(ui.ctx(), &p, &mut st, &mut actions));
        }
        assert!(actions.is_empty());
        let pos = texts
            .iter()
            .find(|t| t.source == aurora_i18n::tr!("translator-held-original"))
            .expect("original choice")
            .rect
            .center();
        click(&mut frames, pos, |ui| recovery(ui.ctx(), &p, &mut st, &mut actions));
        assert!(st.translation_original_confirm);
        assert!(actions.is_empty(), "first click must not send");
        for pressed in [true, false] {
            frames.run(
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                |ui| recovery(ui.ctx(), &p, &mut st, &mut actions),
            );
        }
        assert!(actions.is_empty(), "Enter cannot implicitly confirm an original");
        for _ in 0..3 {
            texts = frames.run(Vec::new(), |ui| recovery(ui.ctx(), &p, &mut st, &mut actions));
        }
        let pos = texts
            .iter()
            .find(|t| t.source == aurora_i18n::tr!("translator-original-send-confirm"))
            .expect("confirmation choice")
            .rect
            .center();
        click(&mut frames, pos, |ui| recovery(ui.ctx(), &p, &mut st, &mut actions));
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], super::super::ConvAction::SendOriginal { .. }));
        assert!(st.translation_recovery.is_none());
    }

    #[test]
    #[cfg(feature = "auroratt-developer")]
    fn translator_panel_keeps_the_usage_link_reachable_in_a_short_viewport() {
        fn contains_text(shape: &egui::Shape, clip: egui::Rect, expected: &str) -> bool {
            match shape {
                egui::Shape::Text(text) => {
                    text.galley.text() == expected && clip.contains_rect(egui::Rect::from_min_size(text.pos, text.galley.size()))
                }
                egui::Shape::Vec(shapes) => shapes.iter().any(|shape| contains_text(shape, clip, expected)),
                _ => false,
            }
        }
        let ctx = egui::Context::default();
        let p = crate::theme::Theme::default().palette();
        let mut st = ChatUi {
            translation_panel_open: true,
            translation_page: 2,
            ..Default::default()
        };
        let mut visible = false;
        for frame in 0..30 {
            let events = if frame == 6 {
                vec![
                    egui::Event::PointerMoved(egui::pos2(600.0, 200.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -600.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Default::default(),
                    },
                ]
            } else {
                Vec::new()
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 360.0))),
                    time: Some(f64::from(frame) / 60.0),
                    events,
                    ..Default::default()
                },
                |ui| show_for_role(ui.ctx(), &p, &mut st, true),
            );
            visible = output
                .shapes
                .iter()
                .any(|shape| contains_text(&shape.shape, shape.clip_rect, aurora_i18n::tr!("translator-studio-button")));
            output.textures_delta.clear();
        }
        assert!(visible, "the usage link can be reached by scrolling even in a short viewport");
        assert!(!st.take_translation_check(), "scrolling the summary must not contact the service");
    }

    #[cfg(feature = "auroratt-activation")]
    #[test]
    fn gateway_has_no_local_provider_test() {
        let mut frames = Frames::new();
        let p = crate::theme::Theme::default().palette();
        let mut st = ChatUi {
            translation_panel_open: true,
            ..Default::default()
        };
        for _ in 0..4 {
            let (texts, _) = frames.run_with_output(Vec::new(), |ui| show_for_role(ui.ctx(), &p, &mut st, true));
            assert!(!texts.iter().any(|text| text.source == aurora_i18n::tr!("translator-check-button")));
            assert!(!st.take_translation_check());
        }
    }

    #[test]
    fn translator_panel_is_passive_until_the_test_button_is_clicked() {
        let mut frames = Frames::new();
        let p = crate::theme::Theme::default().palette();
        let mut st = ChatUi {
            translation_panel_open: true,
            demo_translator: cfg!(feature = "auroratt-activation"),
            selected: Some(uuid::Uuid::from_u128(42)),
            ..Default::default()
        };
        let mut texts = Vec::new();
        for _ in 0..4 {
            let (painted, output) = frames.run_with_output(Vec::new(), |ui| show_for_role(ui.ctx(), &p, &mut st, true));
            texts = painted;
            assert!(
                texts.iter().all(|text| !text.source.contains('↔')),
                "statistics never duplicate the header language controls"
            );
            assert!(!st.take_translation_check(), "opening or repainting must never request the service");
            assert!(
                output
                    .commands
                    .iter()
                    .all(|command| !matches!(command, egui::OutputCommand::OpenUrl(_)))
            );
        }
        assert!(texts.iter().any(|text| text.source == aurora_i18n::tr!("translator-available")));
        let pos = texts
            .iter()
            .find(|text| text.source == aurora_i18n::tr!("translator-check-button"))
            .expect("test button painted")
            .rect
            .center();
        frames.run(vec![egui::Event::PointerMoved(pos)], |ui| {
            show_for_role(ui.ctx(), &p, &mut st, true)
        });
        for pressed in [true, false] {
            frames.run(
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
                |ui| show_for_role(ui.ctx(), &p, &mut st, true),
            );
        }
        assert!(st.take_translation_check());
        assert!(!st.take_translation_check(), "one click emits one request");
        assert!(matches!(st.translation_health, TranslationHealth::Checking));
    }
}

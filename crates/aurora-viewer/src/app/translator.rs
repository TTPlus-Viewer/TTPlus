//! Private IM translation through the separately packaged Aurora companion.
//!
//! The viewer sends one bounded JSON line at a time over inherited pipes.
//! No socket is opened. The companion calls TT+. Provider credentials stay on the server.
//! Translation diagnostics are kept locally, outside the repository.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const MAX_TEXT: usize = 32 * 1024;
const WORKERS: usize = 2;
const CACHE_ENTRIES: usize = 256;

fn estimated_tokens(text: &str) -> u64 {
    text.chars().count().div_ceil(4).max(1) as u64
}

const IDLE: std::time::Duration = std::time::Duration::from_secs(1800);

#[derive(Default)]
struct ConversationMemory {
    contacts: HashMap<uuid::Uuid, Conversation>,
    last_cleanup: Option<std::time::Instant>,
}
struct Conversation {
    active: std::time::Instant,
    turns: VecDeque<Arc<Turn>>,
}
struct Turn {
    received: Option<std::time::SystemTime>,
    original: String,
    translated: std::sync::OnceLock<String>,
}

fn context_depth(text: &str) -> usize {
    let lower = text.trim().to_lowercase();
    let phrase = lower.trim_matches(|c: char| !c.is_alphabetic());
    if matches!(
        phrase,
        "ciao"
            | "hello"
            | "hey"
            | "hi"
            | "hola"
            | "hallo"
            | "salut"
            | "oi"
            | "bonjour"
            | "buongiorno"
            | "buonasera"
            | "guten abend"
            | "good morning"
            | "good night"
    ) {
        return 0;
    }
    if [
        "a proposito",
        "cambiando discorso",
        "by the way",
        "new topic",
        "übrigens",
        "mudando de assunto",
    ]
    .iter()
    .any(|s| phrase.starts_with(s))
    {
        return 0;
    }
    if [
        "yeah right",
        "as if",
        "ma certo",
        "come no",
        "figurati",
        "na klar",
        "claro que",
        "🙄",
        "😏",
        "😂",
        ";)",
        "😉",
        "lmao",
        "ahah",
        "kkkk",
        "jaja",
        "haha",
        "lol",
        "...",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        return 10;
    }
    if lower.starts_with('*')
        || lower.ends_with(',')
        || matches!(
            phrase.split_whitespace().next(),
            Some(
                "ma" | "però"
                    | "perché"
                    | "e"
                    | "but"
                    | "and"
                    | "because"
                    | "mas"
                    | "porque"
                    | "aber"
                    | "und"
                    | "weil"
                    | "pero"
                    | "mais"
                    | "que"
                    | "che"
                    | "to"
                    | "te"
            )
        )
    {
        return 6;
    }
    if needs_context(text) || phrase.split_whitespace().count() <= 4 {
        return 5;
    }
    if lower.ends_with(['.', '!', '?']) { 1 } else { 2 }
}

impl ConversationMemory {
    fn expire(&mut self, now: std::time::Instant) {
        if self.last_cleanup.is_none_or(|t| now.duration_since(t).as_secs() >= 30) {
            self.contacts.retain(|_, c| now.duration_since(c.active) < IDLE);
            self.last_cleanup = Some(now);
        }
    }
    fn add(
        &mut self,
        id: uuid::Uuid,
        received: Option<std::time::SystemTime>,
        text: &str,
        translated: Option<&str>,
        now: std::time::Instant,
    ) -> Arc<Turn> {
        if self.contacts.len() >= 256
            && !self.contacts.contains_key(&id)
            && let Some(old) = self.contacts.iter().min_by_key(|(_, c)| c.active).map(|(id, _)| *id)
        {
            self.contacts.remove(&old);
        }
        let c = self.contacts.entry(id).or_insert_with(|| Conversation {
            active: now,
            turns: VecDeque::new(),
        });
        if now.duration_since(c.active) >= IDLE {
            c.turns.clear();
        }
        c.active = now;
        let original = excerpt(text);
        if received.is_some()
            && let Some(existing) = c.turns.iter().find(|t| t.received == received && t.original == original)
        {
            return existing.clone();
        }
        if c.turns.len() == 10 {
            c.turns.pop_front();
        }
        let turn = Arc::new(Turn {
            received,
            original,
            translated: Default::default(),
        });
        if let Some(value) = translated.filter(|v| *v != text) {
            let _ = turn.translated.set(excerpt(value));
        }
        c.turns.push_back(turn.clone());
        turn
    }
    fn previous(
        &self,
        id: uuid::Uuid,
        depth: usize,
        now: std::time::Instant,
        until: Option<(std::time::SystemTime, &str)>,
    ) -> Vec<Arc<Turn>> {
        let Some(c) = self.contacts.get(&id).filter(|c| now.duration_since(c.active) < IDLE) else {
            return vec![];
        };
        let end = until
            .and_then(|(time, text)| {
                let original = excerpt(text);
                c.turns.iter().position(|t| t.received == Some(time) && t.original == original)
            })
            .unwrap_or(c.turns.len());
        c.turns.range(end.saturating_sub(depth)..end).cloned().collect()
    }
}

fn excerpt(text: &str) -> String {
    text.split_whitespace()
        .map(|s| {
            if s.contains("://") || s.contains('@') || s.starts_with("www.") {
                "[link]"
            } else {
                s
            }
        })
        .take(80)
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect()
}

fn render_context(turns: &[Arc<Turn>]) -> String {
    let mut budget = 4000;
    let mut rows = Vec::new();
    for t in turns.iter().rev() {
        let mut row = serde_json::json!({"speaker":if t.received.is_some(){"contact"}else{"me"},"message":t.original});
        if let Some(value) = t.translated.get() {
            row["translation"] = value.as_str().into();
        }
        let encoded = row.to_string();
        if encoded.len() + 1 > budget {
            break;
        }
        budget -= encoded.len() + 1;
        rows.push(encoded);
    }
    rows.reverse();
    rows.join("\n")
}

fn needs_context(text: &str) -> bool {
    text.trim_start().starts_with('*')
        || text.chars().count() <= 80
            && text.split(|c: char| !c.is_alphabetic()).any(|word| {
                matches!(
                    word.to_lowercase().as_str(),
                    "it" | "this"
                        | "that"
                        | "meu"
                        | "minha"
                        | "isso"
                        | "quello"
                        | "quella"
                        | "lo"
                        | "la"
                        | "suo"
                        | "sua"
                        | "he"
                        | "she"
                        | "they"
                        | "lui"
                        | "lei"
                        | "tu"
                        | "sen"
                        | "sie"
                        | "ella"
                        | "ele"
                        | "ona"
                        | "он"
                        | "она"
                )
            })
}

pub(super) fn is_probably_italian(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.iter().any(|word| {
        matches!(
            word.as_str(),
            "ciao" | "grazie" | "buongiorno" | "buonasera" | "perché" | "perchè" | "vorrei"
        )
    }) {
        return true;
    }
    let clues = words
        .iter()
        .filter(|word| {
            matches!(
                word.as_str(),
                "sono"
                    | "sei"
                    | "siamo"
                    | "siete"
                    | "questo"
                    | "questa"
                    | "quello"
                    | "quella"
                    | "anche"
                    | "però"
                    | "così"
                    | "della"
                    | "degli"
                    | "nella"
                    | "voglio"
                    | "posso"
                    | "abbiamo"
            )
        })
        .count();
    clues >= 2
}

/// Skip an outgoing translation only when the whole line has clear English
/// evidence. Short or mixed-language messages still go through the service.
pub(super) fn is_probably_english(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.len() < 3 || is_probably_italian(text) {
        return false;
    }
    let clues = words
        .iter()
        .filter(|word| {
            matches!(
                word.as_str(),
                "the"
                    | "this"
                    | "that"
                    | "with"
                    | "you"
                    | "your"
                    | "are"
                    | "have"
                    | "would"
                    | "could"
                    | "should"
                    | "please"
                    | "because"
                    | "what"
                    | "when"
                    | "where"
                    | "there"
                    | "here"
                    | "about"
                    | "from"
                    | "just"
                    | "really"
                    | "think"
            )
        })
        .count();
    clues >= 2 && clues * 2 >= words.len().min(8)
}

pub(super) fn reverse_glossary(glossary: &str) -> String {
    glossary
        .split(';')
        .filter_map(|entry| {
            let (source, target) = entry.trim().split_once('=')?;
            let (source, target) = (source.trim(), target.trim());
            (!source.is_empty() && !target.is_empty()).then(|| format!("{target}={source}"))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Messages with no language do not need to leave the viewer. `emojis`
/// knows the bases; the other accepted code points combine them into flags,
/// skin tones, keycaps and ZWJ families. Text emoticons are deliberately an
/// explicit list so punctuation such as `...` is not bypassed by mistake.
pub(super) fn has_only_emoji_or_emoticons(text: &str) -> bool {
    let mut any = false;
    for token in text.split_whitespace() {
        if is_text_emoticon(token) || is_emoji_run(token) {
            any = true;
        } else {
            return false;
        }
    }
    any
}

fn non_translatable_token(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| c.is_ascii_punctuation() && !matches!(c, '/' | ':' | '@' | '.'));
    let lower = trimmed.to_ascii_lowercase();
    let universal = matches!(lower.as_str(), "ok" | "lol" | "lmao" | "rofl" | "afk" | "ty" | "thx" | "np" | "gg");
    let url = ["http://", "https://", "www.", "secondlife://", "hop://"]
        .iter()
        .any(|prefix| lower.starts_with(prefix));
    let email = trimmed
        .split_once('@')
        .is_some_and(|(left, right)| !left.is_empty() && right.contains('.'));
    let dotted_name = trimmed.split_once('.').is_some_and(|(left, right)| {
        !left.is_empty()
            && !right.is_empty()
            && left.chars().all(char::is_alphanumeric)
            && right.chars().all(char::is_alphanumeric)
            && (left.chars().next().is_some_and(char::is_uppercase) && right.chars().next().is_some_and(char::is_uppercase)
                || left.chars().chain(right.chars()).any(|c| c.is_ascii_digit()))
    });
    let number = trimmed
        .trim_start_matches(['$', '€', '£', '¥'])
        .trim_start_matches("L$")
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '%' | '+' | '-'));
    universal || url || email || dotted_name || number
}

pub(super) fn bypasses_translation(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if has_only_emoji_or_emoticons(trimmed) {
        return true;
    }
    if trimmed == "/me" {
        return true;
    }
    let mut any = false;
    for token in trimmed.split_whitespace() {
        if is_text_emoticon(token)
            || is_emoji_run(token)
            || non_translatable_token(token)
            || token.chars().all(|c| !c.is_alphabetic() && !c.is_numeric())
        {
            any = true;
        } else {
            return false;
        }
    }
    any
}

/// Protect the current contact automatically while leaving the user's manual
/// glossary untouched and visible. The exact display name is enough: its
/// individual words may still be ordinary language and must remain
/// translatable elsewhere.
pub(super) fn contact_glossary(manual: &str, contact: &str) -> String {
    // The hosted service receives no automatic contact metadata.
    if cfg!(feature = "auroratt-activation") {
        return manual.to_owned();
    }
    let contact = contact.trim();
    if contact.is_empty() || contact.len() > 128 || contact.contains(['=', ';', '\n']) {
        return manual.to_owned();
    }
    let mut glossary = manual.to_owned();
    if !glossary.is_empty() {
        glossary.push(';');
    }
    glossary.push_str(contact);
    glossary.push('=');
    glossary.push_str(contact);
    glossary.truncate(4_096);
    glossary
}

fn effective_glossary<'a>(glossary: &'a str, text: &str) -> &'a str {
    let (manual, last) = glossary.rsplit_once(';').unwrap_or(("", glossary));
    if let Some((source, target)) = last.split_once('=')
        && source == target
        && !text.contains(source.trim())
    {
        return manual;
    }
    glossary
}

fn is_text_emoticon(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        ":)" | ":-)"
            | ";)"
            | ";-)"
            | ":d"
            | ":-d"
            | "xd"
            | "x-d"
            | ":p"
            | ":-p"
            | ":("
            | ":-("
            | ":/"
            | ":\\"
            | ":|"
            | "<3"
            | "^_^"
            | "-_-"
            | "t_t"
            | "o_o"
    )
}

fn is_emoji_run(token: &str) -> bool {
    let mut base = false;
    let chars: Vec<char> = token.chars().collect();
    for (index, c) in chars.iter().copied().enumerate() {
        let scalar = c as u32;
        let regional = ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
        let keycap_seed = matches!(c, '#' | '*' | '0'..='9') && chars.get(index + 1..).is_some_and(|rest| rest.contains(&'\u{20E3}'));
        if regional || keycap_seed {
            base = true;
            continue;
        }
        let component = matches!(c, '\u{200D}' | '\u{FE0E}' | '\u{FE0F}' | '\u{20E3}')
            || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
            || (0xE0020..=0xE007F).contains(&scalar);
        if component {
            continue;
        }
        if emojis::get(c.to_string().as_str()).is_none() {
            return false;
        }
        base = true;
    }
    base
}

#[derive(Debug)]
pub(super) enum Purpose {
    Incoming {
        manual: bool,
        session: uuid::Uuid,
        from: String,
        time: std::time::SystemTime,
    },
    Outgoing {
        to: uuid::Uuid,
        retry: Option<u64>,
        preview: bool,
    },
    ProfileBio {
        id: uuid::Uuid,
    },
}

impl Purpose {
    /// Keep both directions of one direct conversation on the same serial
    /// worker while allowing unrelated conversations to translate in
    /// parallel. Direct IM session ids are the other resident's id.
    fn lane(&self) -> usize {
        let id = match self {
            Purpose::Incoming { session, .. } => session,
            Purpose::Outgoing { to, .. } => to,
            Purpose::ProfileBio { id } => id,
        };
        id.as_bytes()
            .iter()
            .fold(0_usize, |hash, byte| hash.wrapping_mul(31).wrapping_add(usize::from(*byte)))
            % WORKERS
    }
}

#[derive(Debug)]
pub(super) struct Outcome {
    pub(super) recovered: bool,
    cacheable: bool,
    pub(super) purpose: Purpose,
    pub(super) original: String,
    pub(super) translation: Result<String, Failure>,
    source: &'static str,
    pub(super) target: &'static str,
    glossary: String,
    style: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    NotConfigured,
    Authentication,
    RateLimited,
    AvatarBlocked,
    AvatarPending,
    Refused,
    ServiceUnavailable,
    Unavailable,
    InvalidResponse,
}

#[cfg(feature = "auroratt-activation")]
#[derive(serde::Serialize)]
struct Actor {
    id: String,
    name: String,
}

struct Job {
    #[cfg(feature = "auroratt-activation")]
    gateway: String,
    #[cfg(feature = "auroratt-activation")]
    actor: Option<Actor>,
    context: Vec<Arc<Turn>>,
    incoming_turn: Option<Arc<Turn>>,
    queued_at: std::time::Instant,
    purpose: Purpose,
    original: String,
    source: &'static str,
    target: &'static str,
    glossary: String,
    style: String,
}

pub(super) struct Translator {
    no_context: bool,
    memory: Mutex<ConversationMemory>,
    offline: bool,
    health: Arc<Mutex<Health>>,
    jobs: Vec<crossbeam_channel::Sender<Job>>,
    completed: crossbeam_channel::Sender<Outcome>,
    outcomes: crossbeam_channel::Receiver<Outcome>,
    pending: Arc<AtomicUsize>,
    cache: std::sync::Mutex<TranslationCache>,
    metrics: Arc<Metrics>,
}

#[derive(Default)]
struct Metrics {
    history: crate::translation_usage::Store,
    service_error: Mutex<Option<Failure>>,
    successful_calls: AtomicU64,
    check_calls: AtomicU64,
    thought_tokens: AtomicU64,
    cached_tokens: AtomicU64,
    requests: AtomicU64,
    cache_hits: AtomicU64,
    language_skips: AtomicU64,
    bypass_skips: AtomicU64,
    estimated_tokens_saved: AtomicU64,
    quality_retries: AtomicU64,
    successes: AtomicU64,
    errors: AtomicU64,
    retries: AtomicU64,
    latency_ms: AtomicU64,
    input_tokens: AtomicU64,
    output_tokens: AtomicU64,
    directions: Mutex<DirectionMetrics>,
}

#[derive(Default)]
struct DirectionMetrics {
    incoming: DirectionState,
    outgoing: DirectionState,
    last_error: Option<(u64, Failure)>,
}

#[derive(Default)]
struct DirectionState {
    completed: u64,
    successes: u64,
    total_ms: u64,
    queue_ms: u64,
    service_ms: u64,
    network_retries: u64,
    errors: u64,
    quality_retries: u64,
    recent_ms: VecDeque<u64>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct DirectionDiagnostics {
    pub(super) completed: u64,
    pub(super) latency_samples: u64,
    pub(super) average_ms: Option<u64>,
    pub(super) average_queue_ms: Option<u64>,
    pub(super) average_service_ms: Option<u64>,
    pub(super) network_retries: u64,
    pub(super) median_ms: Option<u64>,
    pub(super) p95_ms: Option<u64>,
    pub(super) errors: u64,
    pub(super) quality_retries: u64,
}

impl DirectionState {
    fn record(&mut self, result: &Result<(String, Usage), Failure>, quality_retried: bool, queue_ms: u64, service_ms: u64) {
        self.completed += 1;
        self.queue_ms = self.queue_ms.saturating_add(queue_ms);
        self.service_ms = self.service_ms.saturating_add(service_ms);
        self.quality_retries += u64::from(quality_retried);
        match result {
            Ok((_, usage)) => {
                self.successes += 1;
                self.network_retries = self.network_retries.saturating_add(u64::from(usage.retries));
                self.total_ms = self.total_ms.saturating_add(usage.latency_ms);
                if self.recent_ms.len() == 128 {
                    self.recent_ms.pop_front();
                }
                self.recent_ms.push_back(usage.latency_ms);
            }
            Err(_) => self.errors += 1,
        }
    }

    fn snapshot(&self) -> DirectionDiagnostics {
        let mut times: Vec<_> = self.recent_ms.iter().copied().collect();
        times.sort_unstable();
        let count = times.len();
        DirectionDiagnostics {
            completed: self.completed,
            latency_samples: self.successes,
            average_ms: (self.successes > 0).then(|| self.total_ms / self.successes),
            average_queue_ms: (self.completed > 0).then(|| self.queue_ms / self.completed),
            average_service_ms: (self.completed > 0).then(|| self.service_ms / self.completed),
            network_retries: self.network_retries,
            median_ms: (count >= 5).then(|| times[count / 2]),
            p95_ms: (count >= 20).then(|| times[(count * 95).div_ceil(100) - 1]),
            errors: self.errors,
            quality_retries: self.quality_retries,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Diagnostics {
    pub(super) successful_calls: u64,
    pub(super) check_calls: u64,
    pub(super) thought_tokens: u64,
    pub(super) cached_tokens: u64,
    pub(super) requests: u64,
    pub(super) cache_hits: u64,
    pub(super) language_skips: u64,
    pub(super) bypass_skips: u64,
    pub(super) estimated_tokens_saved: u64,
    pub(super) quality_retries: u64,
    pub(super) errors: u64,
    pub(super) retries: u64,
    pub(super) average_ms: u64,
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
    pub(super) incoming: DirectionDiagnostics,
    pub(super) outgoing: DirectionDiagnostics,
    pub(super) last_error: Option<(u64, Failure)>,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct CacheKey {
    text: String,
    source: &'static str,
    target: &'static str,
    glossary: String,
    style: String,
}

#[derive(Default)]
struct TranslationCache {
    values: HashMap<CacheKey, String>,
    order: VecDeque<CacheKey>,
}

impl TranslationCache {
    fn get(&self, text: &str, source: &'static str, target: &'static str, glossary: &str, style: &str) -> Option<String> {
        self.values
            .get(&CacheKey {
                text: text.to_owned(),
                source,
                target,
                glossary: glossary.to_owned(),
                style: style.to_owned(),
            })
            .cloned()
    }

    fn insert(&mut self, key: CacheKey, translation: String) {
        if let Some(value) = self.values.get_mut(&key) {
            *value = translation;
            return;
        }
        while self.values.len() >= CACHE_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.values.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.values.insert(key, translation);
    }
}

impl Translator {
    pub(super) fn usage_history(&self) -> Option<crate::translation_usage::Snapshot> {
        self.metrics.history.snapshot()
    }
    pub(super) fn health(&self) -> Health {
        let health = *self.health.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(health, Health::Checking) {
            return health;
        }
        let error = *self.metrics.service_error.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(error) = error {
            return Health::Failed(error);
        }
        if !matches!(health, Health::MissingCompanion) && self.metrics.successful_calls.load(Ordering::Relaxed) != 0 {
            // A successful chat request recovers from a previous failed manual
            // check without requiring another quota-consuming probe.
            return Health::Ready;
        }
        health
    }

    pub(super) fn check_service(&self) {
        if self.offline {
            return;
        }
        {
            let mut health = self.health.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if matches!(*health, Health::Checking) {
                return;
            }
            *health = Health::Checking;
        }
        let health = self.health.clone();
        let metrics = self.metrics.clone();
        let spawned = std::thread::Builder::new().name("aurora-translator-check".into()).spawn(move || {
            if !companion_path().is_some_and(|path| path.is_file()) {
                *health.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Health::MissingCompanion;
                return;
            }
            metrics.check_calls.fetch_add(1, Ordering::Relaxed);
            let result = check_service();
            *metrics.service_error.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = result.as_ref().err().copied();
            let mut counts = crate::translation_usage::Counts {
                checks: 1,
                errors: u64::from(result.is_err()),
                ..Default::default()
            };
            if let Ok(usage) = &result {
                usage_counts(&mut counts, usage);
            }
            metrics.history.record(counts);
            let state = match result {
                Ok(usage) => {
                    // Tests are listed separately from conversational translations and latency.
                    metrics.successful_calls.fetch_add(1, Ordering::Relaxed);
                    metrics.input_tokens.fetch_add(u64::from(usage.input_tokens), Ordering::Relaxed);
                    metrics.output_tokens.fetch_add(u64::from(usage.output_tokens), Ordering::Relaxed);
                    metrics.thought_tokens.fetch_add(u64::from(usage.thought_tokens), Ordering::Relaxed);
                    metrics.cached_tokens.fetch_add(u64::from(usage.cached_tokens), Ordering::Relaxed);
                    metrics.retries.fetch_add(u64::from(usage.retries), Ordering::Relaxed);
                    Health::Ready
                }
                Err(failure) => Health::Failed(failure),
            };
            *health.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = state;
        });
        if spawned.is_err() {
            *self.health.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Health::Failed(Failure::Unavailable);
        }
    }

    pub(super) fn new(offline: bool) -> Self {
        let (done, outcomes) = crossbeam_channel::bounded::<Outcome>(64);
        let pending = Arc::new(AtomicUsize::new(0));
        let metrics = Arc::new(Metrics {
            history: crate::translation_usage::Store::new(!offline),
            ..Default::default()
        });
        let mut jobs = Vec::with_capacity(WORKERS);
        for lane in 0..if offline { 0 } else { WORKERS } {
            let (send, work) = crossbeam_channel::bounded::<Job>(32);
            let worker_pending = pending.clone();
            let worker_done = done.clone();
            let worker_metrics = metrics.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("aurora-im-translator-{lane}"))
                .spawn(move || worker(work, worker_done, worker_pending, worker_metrics));
            if let Err(error) = spawned {
                log::warn!("IM translator worker {lane} could not start: {error}");
            }
            jobs.push(send);
        }
        Self {
            no_context: false,
            memory: Mutex::default(),
            offline,
            health: Arc::new(Mutex::new(if companion_path().is_some_and(|path| path.is_file()) {
                Health::Unchecked
            } else {
                Health::MissingCompanion
            })),
            jobs,
            completed: done,
            outcomes,
            pending,
            cache: std::sync::Mutex::new(TranslationCache::default()),
            metrics,
        }
    }

    pub(super) fn set_context(&mut self, enabled: bool) {
        if !enabled && !self.no_context {
            *self.memory.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = ConversationMemory::default();
        }
        self.no_context = !enabled;
    }

    pub(super) fn remember(&self, id: uuid::Uuid, received: Option<std::time::SystemTime>, text: &str, translation: Option<&str>) {
        if !self.offline && !self.no_context {
            self.memory.lock().unwrap_or_else(std::sync::PoisonError::into_inner).add(
                id,
                received,
                text,
                translation,
                std::time::Instant::now(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn submit(
        &self,
        _login: Option<&aurora_net::LoginResponse>,
        purpose: Purpose,
        text: String,
        source: &'static str,
        target: &'static str,
        glossary: &str,
        style: &str,
    ) -> bool {
        #[cfg(feature = "auroratt-activation")]
        if !crate::ui::license::translation_available() {
            return false;
        }
        if self.offline || text.is_empty() || text.len() > MAX_TEXT {
            return false;
        }
        self.metrics.requests.fetch_add(1, Ordering::Relaxed);
        // An identity entry for an absent display name cannot affect the prompt.
        // Keep the manual glossary and all names actually used in the message.
        let glossary = effective_glossary(glossary, &text);
        // Snapshot earlier turns only. A queued fragment can see its predecessor's
        // translation when the same serial worker finishes it.
        let now = std::time::Instant::now();
        let depth = context_depth(&text);
        let (context, incoming_turn) = if self.no_context || matches!(&purpose, Purpose::Incoming { manual: true, .. }) {
            (vec![], None)
        } else {
            let mut memory = self.memory.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match &purpose {
                Purpose::Incoming { session, time, .. } => {
                    let history = memory.previous(*session, depth, now, Some((*time, &text)));
                    let current = memory.add(*session, Some(*time), &text, None, now);
                    (history, Some(current))
                }
                Purpose::Outgoing { to, .. } => (memory.previous(*to, depth, now, None), None),
                Purpose::ProfileBio { .. } => (vec![], None),
            }
        };
        let cached = (context.is_empty() && !needs_context(&text))
            .then(|| {
                self.cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .get(&text, source, target, glossary, style)
            })
            .flatten();
        if let Some(translation) = cached {
            if let Some(turn) = &incoming_turn {
                let _ = turn.translated.set(excerpt(&translation));
            }
            self.metrics.cache_hits.fetch_add(1, Ordering::Relaxed);
            self.metrics
                .estimated_tokens_saved
                .fetch_add(estimated_tokens(&text), Ordering::Relaxed);
            log::info!("IM translation: memory cache hit");
            return self
                .completed
                .try_send(Outcome {
                    recovered: false,
                    cacheable: false,
                    purpose,
                    original: text,
                    translation: Ok(translation),
                    source,
                    target,
                    glossary: glossary.to_owned(),
                    style: style.to_owned(),
                })
                .is_ok();
        }
        let lane = purpose.lane();
        self.pending.fetch_add(1, Ordering::Relaxed);
        let sent = self.jobs[lane]
            .try_send(Job {
                #[cfg(feature = "auroratt-activation")]
                gateway: uuid::Uuid::new_v4().to_string(),
                #[cfg(feature = "auroratt-activation")]
                actor: _login.filter(|me| !me.agent_id.is_nil() && crate::ui::license::avatar_trial()).map(|me| Actor {
                    id: me.agent_id.to_string(),
                    name: format!("{} {}", me.first_name, me.last_name),
                }),
                context,
                incoming_turn,
                queued_at: std::time::Instant::now(),
                purpose,
                original: text,
                source,
                target,
                glossary: glossary.to_owned(),
                style: style.to_owned(),
            })
            .is_ok();
        if !sent {
            self.pending.fetch_sub(1, Ordering::Relaxed);
        }
        sent
    }

    pub(super) fn take(&self) -> Vec<Outcome> {
        self.memory
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .expire(std::time::Instant::now());
        let outcomes: Vec<Outcome> = self.outcomes.try_iter().collect();
        let mut cache = self.cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for outcome in &outcomes {
            if let Ok(translation) = &outcome.translation
                && outcome.cacheable
                && !needs_context(&outcome.original)
            {
                cache.insert(
                    CacheKey {
                        text: outcome.original.clone(),
                        source: outcome.source,
                        target: outcome.target,
                        glossary: outcome.glossary.clone(),
                        style: outcome.style.clone(),
                    },
                    translation.clone(),
                );
            }
        }
        outcomes
    }

    pub(super) fn busy(&self) -> bool {
        self.pending.load(Ordering::Relaxed) != 0
    }

    pub(super) fn note_language_skip(&self) {
        self.metrics.language_skips.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn note_bypass(&self, text: &str) {
        self.metrics.bypass_skips.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .estimated_tokens_saved
            .fetch_add(estimated_tokens(text), Ordering::Relaxed);
    }

    pub(super) fn diagnostics(&self) -> Diagnostics {
        let successes = self.metrics.successes.load(Ordering::Relaxed).max(1);
        let directions = self.metrics.directions.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Diagnostics {
            successful_calls: self.metrics.successful_calls.load(Ordering::Relaxed),
            check_calls: self.metrics.check_calls.load(Ordering::Relaxed),
            thought_tokens: self.metrics.thought_tokens.load(Ordering::Relaxed),
            cached_tokens: self.metrics.cached_tokens.load(Ordering::Relaxed),
            requests: self.metrics.requests.load(Ordering::Relaxed),
            cache_hits: self.metrics.cache_hits.load(Ordering::Relaxed),
            language_skips: self.metrics.language_skips.load(Ordering::Relaxed),
            bypass_skips: self.metrics.bypass_skips.load(Ordering::Relaxed),
            estimated_tokens_saved: self.metrics.estimated_tokens_saved.load(Ordering::Relaxed),
            quality_retries: self.metrics.quality_retries.load(Ordering::Relaxed),
            errors: self.metrics.errors.load(Ordering::Relaxed),
            retries: self.metrics.retries.load(Ordering::Relaxed),
            average_ms: self.metrics.latency_ms.load(Ordering::Relaxed) / successes,
            input_tokens: self.metrics.input_tokens.load(Ordering::Relaxed),
            output_tokens: self.metrics.output_tokens.load(Ordering::Relaxed),
            incoming: directions.incoming.snapshot(),
            outgoing: directions.outgoing.snapshot(),
            last_error: directions.last_error,
        }
    }
}

#[derive(Serialize)]
struct Request<'a> {
    #[cfg(feature = "auroratt-activation")]
    kind: &'a str,
    #[cfg(feature = "auroratt-activation")]
    request: &'a str,
    #[cfg(feature = "auroratt-activation")]
    #[serde(skip_serializing_if = "Option::is_none")]
    actor: Option<&'a Actor>,
    id: u64,
    text: &'a str,
    source: Option<&'a str>,
    target: &'a str,
    glossary: &'a str,
    style: &'a str,
    context: &'a str,
}

#[derive(Deserialize)]
struct Reply {
    id: u64,
    translation: Option<String>,
    error: Option<String>,
    usage: Option<Usage>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    input_tokens: u32,
    output_tokens: u32,
    thought_tokens: u32,
    cached_tokens: u32,
    latency_ms: u64,
    retries: u32,
}

struct Companion {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

#[derive(Clone, Copy, Default)]
pub(super) enum Health {
    #[default]
    Unchecked,
    MissingCompanion,
    Checking,
    Ready,
    Failed(Failure),
}

fn companion_path() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok().map(|current| {
        current.with_file_name(if cfg!(feature = "auroratt-activation") {
            "TTPlusActivation.exe"
        } else if cfg!(windows) {
            "aurora-translator.exe"
        } else {
            "aurora-translator"
        })
    })
}

// A human-requested check starts a separate short-lived companion: no chat data,
// conversation context or cached credential is reused, and no grid action is sent.
fn check_service() -> Result<Usage, Failure> {
    #[cfg(feature = "auroratt-activation")]
    if !crate::ui::license::dev() {
        return Err(Failure::Unavailable);
    }
    let mut process = Companion::start_with_args(&["--health-check"])?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match process._child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = process._child.kill();
                let _ = process._child.wait();
                return Err(Failure::Unavailable);
            }
        }
    }
    let mut line = String::new();
    std::io::Read::take(&mut process.output, 64 * 1024)
        .read_line(&mut line)
        .map_err(|_| Failure::Unavailable)?;
    let reply: Reply = serde_json::from_str(&line).map_err(|_| Failure::Unavailable)?;
    parse_reply(reply, 1).map(|(_, usage)| usage)
}

fn parse_reply(reply: Reply, id: u64) -> Result<(String, Usage), Failure> {
    if reply.id != id {
        return Err(Failure::Unavailable);
    }
    let usage = reply.usage.unwrap_or_default();
    match (reply.translation, reply.error.as_deref()) {
        (Some(text), None) if !text.trim().is_empty() => Ok((text, usage)),
        (_, Some("not_configured")) => Err(Failure::NotConfigured),
        (_, Some("authentication")) => Err(Failure::Authentication),
        (_, Some("rate_limited")) => Err(Failure::RateLimited),
        (_, Some("avatar_blocked")) => Err(Failure::AvatarBlocked),
        (_, Some("avatar_pending")) => Err(Failure::AvatarPending),
        (_, Some("service_refused")) => Err(Failure::Refused),
        (_, Some("service_unavailable")) => Err(Failure::ServiceUnavailable),
        (_, Some("invalid_response")) => Err(Failure::InvalidResponse),
        _ => Err(Failure::Unavailable),
    }
}

impl Companion {
    fn start() -> Result<Self, Failure> {
        Self::start_with_args(&[])
    }

    fn start_with_args(args: &[&str]) -> Result<Self, Failure> {
        let path = companion_path().ok_or(Failure::Unavailable)?;
        let mut command = Command::new(path);
        #[cfg(feature = "auroratt-activation")]
        command.arg("--gateway");
        command.args(args);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            // The companion is a pipe worker, not an interactive console.
            // Keep --configure launches visible when the human starts them,
            // while viewer-owned translation runs invisibly in the background.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|_| Failure::Unavailable)?;
        let input = child.stdin.take().ok_or(Failure::Unavailable)?;
        let output = child.stdout.take().ok_or(Failure::Unavailable)?;
        Ok(Self {
            _child: child,
            input,
            output: BufReader::new(output),
        })
    }

    fn translate(&mut self, id: u64, job: &Job, context: &str) -> Result<(String, Usage), Failure> {
        serde_json::to_writer(
            &mut self.input,
            &Request {
                #[cfg(feature = "auroratt-activation")]
                request: &job.gateway,
                #[cfg(feature = "auroratt-activation")]
                actor: job.actor.as_ref(),
                #[cfg(feature = "auroratt-activation")]
                kind: match job.purpose {
                    Purpose::Incoming { .. } => "in",
                    Purpose::Outgoing { .. } => "out",
                    Purpose::ProfileBio { .. } => "bio",
                },
                id,
                text: &job.original,
                source: (job.source != "auto").then_some(job.source),
                target: job.target,
                glossary: &job.glossary,
                style: &job.style,
                context,
            },
        )
        .map_err(|_| Failure::Unavailable)?;
        self.input.write_all(b"\n").map_err(|_| Failure::Unavailable)?;
        self.input.flush().map_err(|_| Failure::Unavailable)?;
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(|_| Failure::Unavailable)?;
        let reply: Reply = serde_json::from_str(&line).map_err(|_| Failure::Unavailable)?;
        if reply.id != id {
            return Err(Failure::Unavailable);
        }
        let usage = reply.usage.unwrap_or_default();
        if usage.latency_ms != 0 {
            log::info!(
                "IM translation: {} ms, {} input tokens ({} cached), {} output, {} thought",
                usage.latency_ms,
                usage.input_tokens,
                usage.cached_tokens,
                usage.output_tokens,
                usage.thought_tokens
            );
        }
        parse_reply(
            Reply {
                usage: Some(usage),
                ..reply
            },
            id,
        )
    }
}

fn worker(
    jobs: crossbeam_channel::Receiver<Job>,
    done: crossbeam_channel::Sender<Outcome>,
    pending: Arc<AtomicUsize>,
    metrics: Arc<Metrics>,
) {
    // Start before the first message so process creation and Credential
    // Manager access are not on the first translation's critical path.
    let mut companion = Companion::start().ok();
    let mut id = 0_u64;

    for job in jobs {
        let queue_ms = job.queued_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        let service_started = std::time::Instant::now();
        let incoming = matches!(&job.purpose, Purpose::Incoming { .. });
        let mut history = render_context(&job.context);
        if !history.is_empty() {
            let role = if incoming { "contact" } else { "me" };
            history.push_str(&format!("\n{{\"current_speaker\":\"{role}\"}}"));
        }
        let context = history.as_str();
        id = id.wrapping_add(1).max(1);
        let mut result = match companion.as_mut() {
            Some(process) => process.translate(id, &job, context),
            None => match Companion::start() {
                Ok(mut process) => {
                    let result = process.translate(id, &job, context);
                    companion = Some(process);
                    result
                }
                Err(error) => Err(error),
            },
        };
        #[cfg(feature = "auroratt-activation")]
        crate::ui::license::refresh_after_job();
        let quality_retried = !cfg!(feature = "auroratt-activation") && matches!(result, Err(Failure::InvalidResponse));
        if quality_retried {
            metrics.quality_retries.fetch_add(1, Ordering::Relaxed);
            id = id.wrapping_add(1).max(1);
            if let Some(process) = companion.as_mut() {
                result = process.translate(id, &job, context);
            }
        }
        if !cfg!(feature = "auroratt-activation") && matches!(result, Err(Failure::Unavailable)) {
            companion = None;
            // A pipe may close between two messages. Translation has no side
            // effect, so one fresh-process retry is safe and bounded. Service
            // responses are retried only by the bounded quality pass above.
            std::thread::sleep(std::time::Duration::from_millis(250));
            if let Ok(mut process) = Companion::start() {
                result = process.translate(id, &job, context);
                companion = Some(process);
            }
        }
        if result.is_err() {
            companion = None;
        }
        match &result {
            Ok((_, usage)) => {
                metrics.successful_calls.fetch_add(1, Ordering::Relaxed);
                metrics.thought_tokens.fetch_add(u64::from(usage.thought_tokens), Ordering::Relaxed);
                metrics.cached_tokens.fetch_add(u64::from(usage.cached_tokens), Ordering::Relaxed);
                metrics.successes.fetch_add(1, Ordering::Relaxed);
                metrics.latency_ms.fetch_add(usage.latency_ms, Ordering::Relaxed);
                metrics.input_tokens.fetch_add(u64::from(usage.input_tokens), Ordering::Relaxed);
                metrics.output_tokens.fetch_add(u64::from(usage.output_tokens), Ordering::Relaxed);
                metrics.retries.fetch_add(u64::from(usage.retries), Ordering::Relaxed);
            }
            Err(_) => {
                metrics.errors.fetch_add(1, Ordering::Relaxed);
            }
        }
        let service_ms = service_started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        *metrics.service_error.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = result.as_ref().err().copied();
        let mut counts = crate::translation_usage::Counts::default();
        if let Ok((_, usage)) = &result {
            usage_counts(&mut counts, usage);
            match job.purpose {
                Purpose::Incoming { .. } => counts.incoming = 1,
                Purpose::Outgoing { .. } => counts.outgoing = 1,
                Purpose::ProfileBio { .. } => counts.profiles = 1,
            }
        } else {
            counts.errors = 1;
        }
        metrics.history.record(counts);
        if !matches!(&job.purpose, Purpose::ProfileBio { .. }) {
            let mut directions = metrics.directions.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let direction = if incoming {
                &mut directions.incoming
            } else {
                &mut directions.outgoing
            };
            direction.record(&result, quality_retried, queue_ms, service_ms);
            if let Err(failure) = &result {
                directions.last_error = Some((
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                    *failure,
                ));
            }
        }
        if cfg!(feature = "auroratt-developer") {
            crate::ui::chat::record_translation_metrics(job.source, job.target, service_ms, result.is_err(), quality_retried);
        }
        if let Some(current) = &job.incoming_turn
            && let Ok((translation, _)) = &result
        {
            let _ = current.translated.set(excerpt(translation));
        }
        let translation = result.map(|(text, _)| text);
        let sent = done
            .send(Outcome {
                recovered: quality_retried,
                cacheable: !quality_retried && job.context.is_empty(),
                purpose: job.purpose,
                original: job.original,
                translation,
                source: job.source,
                target: job.target,
                glossary: job.glossary,
                style: job.style,
            })
            .is_ok();
        pending.fetch_sub(1, Ordering::Relaxed);
        if !sent {
            break;
        }
    }
}

fn usage_counts(counts: &mut crate::translation_usage::Counts, usage: &Usage) {
    counts.input = u64::from(usage.input_tokens);
    counts.output = u64::from(usage.output_tokens);
    counts.thought = u64::from(usage.thought_tokens);
    counts.cached = u64::from(usage.cached_tokens);
}

#[cfg(feature = "auroratt-activation")]
pub(super) fn register_login(me: &aurora_net::LoginResponse) {
    if me.agent_id.is_nil() {
        return;
    }
    let actor = Actor { id: me.agent_id.to_string(), name: format!("{} {}", me.first_name, me.last_name) };
    let _ = std::thread::Builder::new().name("license-avatar".into()).spawn(move || {
        // License status may still be loading when the grid login completes.
        for _ in 0..80 {
            if crate::ui::license::avatar_trial() { break; }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if !crate::ui::license::avatar_trial() { return; }
        let Ok(mut process) = Companion::start() else { return };
        let event = serde_json::json!({"id":0,"kind":"avatar_login","request":uuid::Uuid::new_v4().to_string(),"actor":actor,"text":"","target":""});
        let _ = writeln!(process.input, "{event}");
        drop(process.input);
        let _ = process._child.wait();
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_successful_translation_recovers_the_status_after_a_failed_manual_check() {
        let translator = super::Translator::new(true);
        *translator.health.lock().unwrap() = super::Health::Failed(super::Failure::Unavailable);
        *translator.metrics.service_error.lock().unwrap() = Some(super::Failure::Unavailable);
        assert!(matches!(translator.health(), super::Health::Failed(super::Failure::Unavailable)));
        translator.metrics.successful_calls.store(1, super::Ordering::Relaxed);
        *translator.metrics.service_error.lock().unwrap() = None;
        assert!(matches!(translator.health(), super::Health::Ready));
        *translator.metrics.service_error.lock().unwrap() = Some(super::Failure::RateLimited);
        assert!(matches!(translator.health(), super::Health::Failed(super::Failure::RateLimited)));
        assert!(
            translator.jobs.is_empty(),
            "status transitions never start an offline worker or service check"
        );
    }

    #[test]
    fn translator_offline_mode_never_starts_workers_or_accepts_live_checks() {
        let translator = super::Translator::new(true);
        assert!(translator.jobs.is_empty());
        translator.check_service();
        assert!(!matches!(translator.health(), super::Health::Checking));
        assert!(!translator.submit(None,
            super::Purpose::Outgoing {
                to: uuid::Uuid::nil(),
                preview: false,
                retry: None
            },
            "hello".into(),
            "en",
            "it",
            "",
            ""
        ));
        assert_eq!(translator.diagnostics().check_calls, 0);
        assert_eq!(translator.diagnostics().requests, 0);
    }
    #[test]
    fn translator_check_preserves_error_categories_and_rejects_mismatched_replies() {
        for (error, expected) in [
            ("not_configured", super::Failure::NotConfigured),
            ("authentication", super::Failure::Authentication),
            ("rate_limited", super::Failure::RateLimited),
            ("service_unavailable", super::Failure::ServiceUnavailable),
            ("avatar_blocked", super::Failure::AvatarBlocked),
            ("avatar_pending", super::Failure::AvatarPending),
            ("service_refused", super::Failure::Refused),
            ("invalid_response", super::Failure::InvalidResponse),
        ] {
            let reply = super::Reply {
                id: 1,
                translation: None,
                error: Some(error.into()),
                usage: None,
            };
            assert_eq!(super::parse_reply(reply, 1).err(), Some(expected));
        }
        let reply = super::Reply {
            id: 2,
            translation: Some("Good morning.".into()),
            error: None,
            usage: None,
        };
        assert_eq!(super::parse_reply(reply, 1).err(), Some(super::Failure::Unavailable));
        let reply = super::Reply {
            id: 1,
            translation: Some(" ".into()),
            error: None,
            usage: None,
        };
        assert_eq!(super::parse_reply(reply, 1).err(), Some(super::Failure::Unavailable));
    }

    #[test]
    fn translator_check_keeps_usage_and_cached_input_separate() {
        let reply: super::Reply = serde_json::from_str(r#"{"id":1,"translation":"Good morning.","usage":{"inputTokens":24,"outputTokens":3,"thoughtTokens":2,"cachedTokens":12,"latencyMs":90,"retries":1}}"#).expect("synthetic reply");
        let (_, usage) = super::parse_reply(reply, 1).expect("successful check");
        assert_eq!(
            (usage.input_tokens, usage.output_tokens, usage.thought_tokens, usage.cached_tokens),
            (24, 3, 2, 12)
        );
    }

    use super::*;

    #[test]
    fn direction_summary_separates_completed_calls_from_successful_latency_samples() {
        let mut direction = DirectionState::default();
        for ms in 1..=20 {
            direction.record(
                &Ok((
                    String::new(),
                    Usage {
                        latency_ms: ms,
                        ..Default::default()
                    },
                )),
                false,
                5,
                20,
            );
        }
        direction.record(&Err(Failure::InvalidResponse), true, 5, 20);
        let snapshot = direction.snapshot();
        assert_eq!(snapshot.completed, 21);
        assert_eq!(snapshot.latency_samples, 20);
        assert_eq!(snapshot.average_ms, Some(10));
        assert_eq!(snapshot.median_ms, Some(11));
        assert_eq!(snapshot.p95_ms, Some(19));
        assert_eq!(snapshot.errors, 1);
        assert_eq!(snapshot.average_queue_ms, Some(5));
        assert_eq!(snapshot.average_service_ms, Some(20));
        assert_eq!(snapshot.quality_retries, 1);
    }

    #[test]
    fn both_directions_of_a_conversation_use_one_worker() {
        for n in 1..=32 {
            let id = uuid::Uuid::from_u128(n);
            let incoming = Purpose::Incoming {
                manual: false,
                session: id,
                from: String::new(),
                time: std::time::SystemTime::UNIX_EPOCH,
            };
            let outgoing = Purpose::Outgoing {
                to: id,
                preview: false,
                retry: None,
            };
            assert_eq!(incoming.lane(), outgoing.lane());
        }
    }

    #[test]
    fn conversation_snapshot_is_ordered_private_and_expires() {
        let now = std::time::Instant::now();
        let id = uuid::Uuid::from_u128(17);
        let mut memory = ConversationMemory::default();
        for n in 0..11 {
            memory.add(id, None, &format!("line {n}"), None, now);
        }
        let snapshot = memory.previous(id, 10, now, None);
        assert_eq!(snapshot.len(), 10);
        assert_eq!(snapshot[0].original, "line 1");
        assert!(memory.previous(uuid::Uuid::nil(), 10, now, None).is_empty());
        let time = std::time::SystemTime::UNIX_EPOCH;
        let turn = memory.add(id, Some(time), "ciao https://example.com", None, now);
        let next = memory.previous(id, 1, now, None);
        turn.translated.set("hello".into()).unwrap();
        let context = render_context(&next);
        assert!(context.contains("hello") && !context.contains("example.com"));
        assert!(!render_context(&snapshot).contains("hello"));
        let retry = memory.previous(id, 10, now, Some((time, "ciao https://example.com")));
        assert!(!render_context(&retry).contains("ciao"));
        let fragment = memory.previous(id, 1, now, Some((time, "come stai")));
        assert!(render_context(&fragment).contains("ciao"));
        memory.expire(now + IDLE);
        assert!(memory.contacts.is_empty());
    }

    #[test]
    fn short_replies_and_topic_changes_have_different_history_budgets() {
        assert_eq!(context_depth("hey!"), 0);
        assert_eq!(context_depth("by the way what time is it?"), 0);
        assert_eq!(context_depth("yeah right 😂"), 10);
        assert_eq!(context_depth("mas tenho vergonha"), 6);
        assert_eq!(context_depth("meu"), 5);
        assert!(!bypasses_translation("brb"));
        assert!(!bypasses_translation("hahaha"));
    }

    #[test]
    fn unrelated_contact_names_can_reuse_a_cached_translation() {
        let a = effective_glossary("SL=SL;Alice=Alice", "hello there");
        let b = effective_glossary("SL=SL;Bob=Bob", "hello there");
        assert_eq!(a, b);
        assert_eq!(a, "SL=SL");
        assert_eq!(effective_glossary("Alice=Alice", "hello Alice"), "Alice=Alice");
        assert_eq!(effective_glossary("house=casa", "hello"), "house=casa");
        assert!(needs_context("meu"));
        assert!(needs_context("*reden"));
    }

    #[test]
    fn memory_cache_is_bounded_and_scoped_to_the_language_pair() {
        let mut cache = TranslationCache::default();
        for n in 0..=CACHE_ENTRIES {
            cache.insert(
                CacheKey {
                    text: format!("message {n}"),
                    source: "it",
                    target: "en",
                    glossary: String::new(),
                    style: String::new(),
                },
                format!("translation {n}"),
            );
        }
        assert_eq!(cache.values.len(), CACHE_ENTRIES);
        assert!(cache.get("message 0", "it", "en", "", "").is_none());
        assert_eq!(cache.get("message 1", "it", "en", "", "").as_deref(), Some("translation 1"));
        assert!(cache.get("message 1", "it", "de", "", "").is_none());
        assert!(cache.get("message 1", "it", "en", "SL=Second Life", "").is_none());
    }

    #[test]
    fn glossary_reverses_for_incoming_messages() {
        assert_eq!(reverse_glossary("ciao=hi; grazie=thanks"), "hi=ciao; thanks=grazie");
    }

    #[test]
    fn local_italian_detection_is_deliberately_conservative() {
        for text in ["ciao!", "grazie mille", "sono anche stanco", "questo però è bello"] {
            assert!(is_probably_italian(text), "{text}");
        }
        for text in ["nothing", "come here", "non merci", "I am also tired", "ok"] {
            assert!(!is_probably_italian(text), "{text}");
        }
    }

    #[test]
    fn pasted_english_for_english_contact_is_not_translated_into_italian() {
        assert!(is_probably_english("I think you should come here with your friends."));
        assert!(is_probably_english("Could you please tell me where the shop is?"));
        for text in ["come here", "I am ready", "Ciao, are you there?", "sono anche stanco", "hello"] {
            assert!(!is_probably_english(text), "{text}");
        }
    }

    #[test]
    fn emoji_and_text_emoticons_bypass_translation_without_hiding_real_text() {
        for text in ["😀", "😀 😂 ❤️", "👍🏻", "👩‍❤️‍👨", "🇮🇹 🇬🇧", "1️⃣", ":)", "XD <3", "  😘   ;)  "]
        {
            assert!(has_only_emoji_or_emoticons(text), "{text:?}");
        }
        for text in ["", "   ", "ciao 😊", "hi :)", "...", "?", "123", "/me 😘"] {
            assert!(!has_only_emoji_or_emoticons(text), "{text:?}");
        }
    }

    #[test]
    fn nonlinguistic_lines_bypass_but_me_actions_and_mixed_text_do_not() {
        for text in [
            "https://example.com",
            "L$250",
            "... ???",
            "lol 😂",
            "User.Name",
            "test@example.com",
            "/me",
        ] {
            assert!(bypasses_translation(text), "{text:?}");
        }
        for text in [
            "",
            "ciao 😊",
            "ok arrivo",
            "quindi...",
            "user.name",
            "geliyorum.çünkü",
            "var.sorumlulukların",
            "/me sorride",
            "guarda https://example.com",
        ] {
            assert!(!bypasses_translation(text), "{text:?}");
        }
    }

    #[cfg(feature = "auroratt-activation")]
    #[test]
    fn ea5_translation_metadata_excludes_accounts() {
        let glossary = contact_glossary("house=casa", "Private Contact");
        assert_eq!(glossary, "house=casa");
        let body = serde_json::to_value(super::Request {
            kind: "out",
            request: "fixture",
            actor: None,
            id: 1,
            text: "house",
            source: Some("en"),
            target: "it",
            glossary: &glossary,
            style: "",
            context: "",
        })
        .unwrap();
        assert_eq!(body.as_object().unwrap().len(), 9);
        assert!(body.get("username").is_none());
        assert!(!body.to_string().contains("Private Contact"));
    }

    #[cfg(not(feature = "auroratt-activation"))]
    #[test]
    fn the_current_contact_is_an_automatic_identity_glossary_entry() {
        assert_eq!(
            contact_glossary("SL=Second Life", "Nova Example"),
            "SL=Second Life;Nova Example=Nova Example"
        );
        assert_eq!(contact_glossary("SL=Second Life", ""), "SL=Second Life");
        assert_eq!(contact_glossary("SL=Second Life", "bad=name"), "SL=Second Life");
    }
}

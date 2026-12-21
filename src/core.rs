//! Core download engine for ScanX.
//!
//! The engine is UI-agnostic: the CLI and the egui desktop interface both call
//! [`download_chapter`] and receive progress through the [`Events`] trait. All
//! user-facing messages are locale keys resolved through a [`Translator`].

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageReader};
use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT, CONTENT_TYPE, REFERER, RETRY_AFTER};
use serde::{Deserialize, Serialize};
use url::Url;

pub use crate::html::find_images;
use crate::i18n::Translator;
use crate::pdf::write_pdf;

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";
/// Error key used internally to signal a user cancellation.
pub const CANCELLED_KEY: &str = "log.cancelled";

const IMG_EXTS: [&str; 6] = [".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif"];
const MIN_BYTES: u64 = 512;

// Screen resolutions in pixels, portrait orientation. Check your device specs.
const EINK_PROFILES: [(&str, u32, u32, &str); 11] = [
    ("kindle", 1072, 1448, "eink.kindle"),
    ("paperwhite", 1236, 1648, "eink.paperwhite"),
    ("oasis", 1264, 1680, "eink.oasis"),
    ("scribe", 1860, 2480, "eink.scribe"),
    ("kindle-old", 600, 800, "eink.kindle_old"),
    ("kobo-clara", 1072, 1448, "eink.kobo_clara"),
    ("kobo-libra", 1264, 1680, "eink.kobo_libra"),
    ("kobo-sage", 1440, 1920, "eink.kobo_sage_forma"),
    ("kobo-forma", 1440, 1920, "eink.kobo_sage_forma"),
    ("kobo-elipsa", 1404, 1872, "eink.kobo_elipsa"),
    ("kobo-nia", 758, 1024, "eink.kobo_nia"),
];
const EINK_PROFILE_ORDER: [&str; 10] = [
    "kindle",
    "paperwhite",
    "oasis",
    "scribe",
    "kindle-old",
    "kobo-clara",
    "kobo-libra",
    "kobo-sage",
    "kobo-elipsa",
    "kobo-nia",
];

// ------------------------------------------------------------------- errors
#[derive(Debug, Clone)]
pub struct ScanError {
    pub key: String,
    pub params: Vec<(String, String)>,
}

impl ScanError {
    pub fn new(key: &str) -> Self {
        ScanError {
            key: key.to_string(),
            params: Vec::new(),
        }
    }

    pub fn with(key: &str, params: Vec<(&str, String)>) -> Self {
        ScanError {
            key: key.to_string(),
            params: params
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        }
    }

    pub fn localized(&self, t: &Translator) -> String {
        let pairs: Vec<(&str, String)> = self
            .params
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        t.trf(&self.key, &pairs)
    }

    pub fn is_cancelled(&self) -> bool {
        self.key == CANCELLED_KEY
    }
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.key)
    }
}

impl std::error::Error for ScanError {}

/// Localize a [`ScanError`], or wrap an unexpected error.
pub fn describe_error(error: &(dyn std::error::Error + 'static), t: &Translator) -> String {
    match error.downcast_ref::<ScanError>() {
        Some(scan_error) => scan_error.localized(t),
        None => t.trf("error.unexpected", &[("error", error.to_string())]),
    }
}

pub fn cancelled_error() -> ScanError {
    ScanError::new(CANCELLED_KEY)
}

#[derive(Debug, Clone)]
pub struct ValidationIssue {
    pub key: String,
    pub params: Vec<(String, String)>,
}

impl ValidationIssue {
    fn new(key: &str) -> Self {
        ValidationIssue {
            key: key.to_string(),
            params: Vec::new(),
        }
    }

    fn with(key: &str, name: &str, value: String) -> Self {
        ValidationIssue {
            key: key.to_string(),
            params: vec![(name.to_string(), value)],
        }
    }

    pub fn text(&self, t: &Translator) -> String {
        let pairs: Vec<(&str, String)> = self
            .params
            .iter()
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        t.trf(&self.key, &pairs)
    }
}

// ------------------------------------------------------ control & callbacks
/// Events emitted by the engine. Callbacks are invoked from worker threads.
pub trait Events: Send + Sync {
    /// `level` is one of `info`, `success`, `warning`, `error`.
    fn log(&self, level: &str, message: String);
    /// Total number of page images found in the current chapter.
    fn total(&self, _count: usize) {}
    /// Download progress for the current chapter.
    fn progress(&self, current: usize, total: usize) {
        let _ = (current, total);
    }
    /// Called synchronously with the validated page files, before packaging.
    fn preview(&self, name: &str, pages: &[PathBuf]) {
        let _ = (name, pages);
    }
}

/// A sink that discards every event (useful for tests and quiet runs).
pub struct NullEvents;

impl Events for NullEvents {
    fn log(&self, _level: &str, _message: String) {}
}

/// Pause / cancel switch shared by every download thread.
#[derive(Clone)]
pub struct Control {
    inner: Arc<ControlInner>,
}

struct ControlInner {
    paused: Mutex<bool>,
    cancel: AtomicBool,
    offline: AtomicBool,
    signal: Condvar,
}

impl Default for Control {
    fn default() -> Self {
        Control {
            inner: Arc::new(ControlInner {
                paused: Mutex::new(false),
                cancel: AtomicBool::new(false),
                offline: AtomicBool::new(false),
                signal: Condvar::new(),
            }),
        }
    }
}

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pause(&self) {
        *self.inner.paused.lock().unwrap() = true;
    }

    pub fn resume(&self) {
        *self.inner.paused.lock().unwrap() = false;
        self.inner.signal.notify_all();
    }

    pub fn cancel(&self) {
        self.inner.cancel.store(true, Ordering::SeqCst);
        self.resume();
    }

    pub fn is_paused(&self) -> bool {
        *self.inner.paused.lock().unwrap()
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancel.load(Ordering::SeqCst)
    }

    /// Block while paused; return an error as soon as the run is cancelled.
    pub fn checkpoint(&self) -> Result<(), ScanError> {
        loop {
            if self.is_cancelled() {
                return Err(cancelled_error());
            }
            let guard = self.inner.paused.lock().unwrap();
            if !*guard {
                return Ok(());
            }
            let _ = self
                .inner
                .signal
                .wait_timeout(guard, Duration::from_millis(200));
        }
    }

    /// Sleep in small slices so pause and cancel stay responsive.
    pub fn sleep(&self, seconds: f64) -> Result<(), ScanError> {
        let deadline = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
        loop {
            self.checkpoint()?;
            let now = Instant::now();
            if now >= deadline {
                return Ok(());
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(200)));
        }
    }
}

fn now_secs() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

fn jitter() -> f64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    (nanos % 1000) as f64 / 1000.0
}

/// At most `per_second` requests per second across all threads (0 = unlimited).
pub struct RateLimiter {
    interval: f64,
    next: Mutex<f64>,
}

impl RateLimiter {
    pub fn new(per_second: f64) -> Self {
        RateLimiter {
            interval: if per_second > 0.0 {
                1.0 / per_second
            } else {
                0.0
            },
            next: Mutex::new(0.0),
        }
    }

    pub fn wait(&self, ctrl: &Control) -> Result<(), ScanError> {
        if self.interval <= 0.0 {
            return Ok(());
        }
        let delay = {
            let mut next = self.next.lock().unwrap();
            let now = now_secs();
            let slot = if *next > now { *next } else { now };
            *next = slot + self.interval * (0.8 + 0.4 * jitter());
            slot - now
        };
        if delay > 0.0 {
            ctrl.sleep(delay)?;
        }
        Ok(())
    }

    /// Slow down after HTTP 429 / 503 or a `Retry-After` header.
    pub fn penalize(&self, seconds: f64) {
        let mut next = self.next.lock().unwrap();
        let target = now_secs() + seconds.max(0.0);
        if target > *next {
            *next = target;
        }
    }
}

// ------------------------------------------------------------------ helpers
pub fn is_valid_url(url: &str) -> bool {
    match Url::parse(url.trim()) {
        Ok(parsed) => matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some(),
        Err(_) => false,
    }
}

/// Parse `"1,5,10-12"` into `{1, 5, 10, 11, 12}`. Empty text gives an empty set.
pub fn parse_pages(spec: &str) -> Result<HashSet<usize>, ScanError> {
    let mut pages = HashSet::new();
    for part in spec.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        if part.is_empty() {
            continue;
        }
        let invalid = || ScanError::with("error.invalid_pages", vec![("part", part.to_string())]);
        let (start_text, end_text) = match part.split_once('-') {
            Some((a, b)) => (a, Some(b)),
            None => (part, None),
        };
        if start_text.is_empty() || !start_text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        let start: usize = start_text.parse().map_err(|_| invalid())?;
        let end: usize = match end_text {
            Some(text) => {
                if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(invalid());
                }
                text.parse().map_err(|_| invalid())?
            }
            None => start,
        };
        let (low, high) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        if high.saturating_sub(low) > 100_000 {
            return Err(invalid());
        }
        for page in low..=high {
            pages.insert(page);
        }
    }
    Ok(pages)
}

/// Localized E-Ink profile list for the GUI: `(label, profile key)`.
pub fn eink_choices(t: &Translator) -> Vec<(String, Option<String>)> {
    let mut choices = vec![(t.tr("eink.disabled"), None)];
    let mut seen_labels: Vec<&str> = Vec::new();
    for key in EINK_PROFILE_ORDER {
        if let Some((_, _, _, label_key)) = EINK_PROFILES
            .iter()
            .find(|(profile, _, _, _)| *profile == key)
        {
            if seen_labels.contains(label_key) {
                continue;
            }
            seen_labels.push(label_key);
            choices.push((t.tr(label_key), Some(key.to_string())));
        }
    }
    choices
}

/// Resolve `"kindle"`, `"kobo-libra"` or `"1264x1680"` to `(width, height)`.
pub fn parse_eink(spec: &str) -> Result<Option<(u32, u32)>, ScanError> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let key = trimmed.to_lowercase();
    if let Some((_, width, height, _)) = EINK_PROFILES
        .iter()
        .find(|(profile, _, _, _)| *profile == key)
    {
        return Ok(Some((*width, *height)));
    }
    let normalized = key.replace('×', "x");
    if let Some((left, right)) = normalized.split_once('x') {
        let left = left.trim();
        let right = right.trim();
        let valid =
            |text: &str| (3..=5).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        if valid(left) && valid(right) {
            if let (Ok(width), Ok(height)) = (left.parse::<u32>(), right.parse::<u32>()) {
                return Ok(Some((width, height)));
            }
        }
    }
    Err(ScanError::with(
        "error.invalid_eink",
        vec![("spec", trimmed.to_string())],
    ))
}

/// "Kindle" for `"kindle"` and `"Kobo Sage / Forma"` for `"kobo-forma"`.
pub fn eink_display_key(key: &str) -> Option<&'static str> {
    EINK_PROFILES
        .iter()
        .find(|(profile, _, _, _)| *profile == key)
        .map(|(_, _, _, label)| *label)
}

pub fn describe_eink(spec: Option<(u32, u32)>) -> String {
    match spec {
        Some((width, height)) => format!("{}x{}", width, height),
        None => "disabled".to_string(),
    }
}

pub fn slug_for(url: &str) -> String {
    let parsed = match Url::parse(url) {
        Ok(value) => value,
        Err(_) => return "chapter".to_string(),
    };
    let parts: Vec<&str> = parsed
        .path()
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let raw = if parts.is_empty() {
        parsed.host_str().unwrap_or("chapter").to_string()
    } else if parts.len() >= 2 {
        format!("{}_{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        parts[0].to_string()
    };
    let mut cleaned = String::new();
    let mut last_underscore = false;
    for ch in raw.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '.' || ch == '-' {
            cleaned.push(ch);
            last_underscore = false;
        } else if !last_underscore {
            cleaned.push('_');
            last_underscore = true;
        }
    }
    let cleaned = cleaned.trim_matches(|c| c == '.' || c == '_').to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "chapter".to_string();
    }
    cleaned.chars().take(80).collect()
}

const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Turn arbitrary text into a portable file or folder name.
pub fn safe_name(name: &str) -> String {
    let mut cleaned = String::new();
    let mut last_underscore = false;
    for ch in name.chars() {
        if ch.is_control() || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !last_underscore {
                cleaned.push('_');
                last_underscore = true;
            }
        } else {
            cleaned.push(ch);
            last_underscore = false;
        }
    }
    let mut cleaned = cleaned.trim_matches(|c| c == ' ' || c == '.').to_string();
    if cleaned.chars().count() > 120 {
        cleaned = cleaned
            .chars()
            .take(120)
            .collect::<String>()
            .trim_matches(|c| c == ' ' || c == '.')
            .to_string();
    }
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "chapter".to_string();
    }
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        cleaned = format!("_{}", cleaned);
    }
    cleaned
}

pub fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

// ------------------------------------------------------------------ network
pub fn make_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(UA)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(45))
        .gzip(true)
        .build()
        .map_err(|error| error.to_string())
}

/// Called after a connection error: wait until the host is reachable again.
fn wait_for_network(
    url: &str,
    ctrl: &Control,
    events: &dyn Events,
    t: &Translator,
    max_wait: f64,
) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|value| value.to_string()) else {
        return false;
    };
    let port = parsed
        .port_or_known_default()
        .unwrap_or(if parsed.scheme() == "https" { 443 } else { 80 });
    if !ctrl.inner.offline.swap(true, Ordering::SeqCst) {
        events.log("warning", t.tr("log.network_lost"));
    }
    let mut waited = 0.0;
    let mut delay = 2.0f64;
    while waited < max_wait {
        if ctrl.sleep(delay).is_err() {
            return false;
        }
        waited += delay;
        let reachable = format!("{}:{}", host, port)
            .to_socket_addrs()
            .map(|addresses| {
                addresses.into_iter().any(|address| {
                    TcpStream::connect_timeout(&address, Duration::from_secs(5)).is_ok()
                })
            })
            .unwrap_or(false);
        if reachable {
            if ctrl.inner.offline.swap(false, Ordering::SeqCst) {
                events.log("success", t.tr("log.network_restored"));
            }
            return true;
        }
        delay = (delay * 1.5).min(15.0);
    }
    false
}

fn find_browser() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("SCANX_BROWSER") {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let known: &[&str] = if cfg!(target_os = "windows") {
        &[
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
            "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ]
    } else {
        &[]
    };
    for path in known {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let names: &[&str] = if cfg!(target_os = "windows") {
        &["chrome.exe", "chromium.exe", "msedge.exe"]
    } else {
        &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "chrome",
            "microsoft-edge",
        ]
    };
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Fetch chapter HTML through a locally installed Chrome/Chromium (`--dump-dom`).
fn render_with_browser(url: &str) -> Result<String, FetchFailure> {
    let Some(browser) = find_browser() else {
        return Err(FetchFailure::Fatal(ScanError::new("error.render_missing")));
    };
    let output = Command::new(browser)
        .arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--virtual-time-budget=8000")
        .arg(format!("--user-agent={}", UA))
        .arg("--dump-dom")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(result) if result.status.success() => {
            let html = String::from_utf8_lossy(&result.stdout).to_string();
            if html.trim().is_empty() {
                Err(FetchFailure::Fatal(ScanError::new("error.no_images")))
            } else {
                Ok(html)
            }
        }
        Ok(_) => Err(FetchFailure::Fatal(ScanError::new("error.render_missing"))),
        Err(error) => Err(FetchFailure::Fatal(ScanError::with(
            "error.unexpected",
            vec![("error", error.to_string())],
        ))),
    }
}

enum FetchFailure {
    Status(u16),
    Network(String),
    Fatal(ScanError),
}

fn fetch_html(client: &Client, url: &str, render: bool) -> Result<String, FetchFailure> {
    if render {
        return render_with_browser(url);
    }
    let response = client
        .get(url)
        .header(
            ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .send()
        .map_err(|error| FetchFailure::Network(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(FetchFailure::Status(status.as_u16()));
    }
    response
        .text()
        .map_err(|error| FetchFailure::Network(error.to_string()))
}

/// Download chapter HTML with retries and network-drop recovery.
fn fetch_page(
    client: &Client,
    url: &str,
    render: bool,
    ctrl: &Control,
    limiter: &RateLimiter,
    retries: usize,
    events: &dyn Events,
    t: &Translator,
) -> Result<String, ScanError> {
    if render {
        return match render_with_browser(url) {
            Ok(html) => Ok(html),
            Err(FetchFailure::Fatal(error)) => Err(error),
            Err(_) => Err(ScanError::new("error.no_images")),
        };
    }
    let mut attempt = 0usize;
    let mut drops = 0usize;
    loop {
        ctrl.checkpoint()?;
        limiter.wait(ctrl)?;
        match fetch_html(client, url, false) {
            Ok(html) => return Ok(html),
            Err(FetchFailure::Network(_)) => {
                drops += 1;
                if drops > 20 || !wait_for_network(url, ctrl, events, t, 1800.0) {
                    return Err(ScanError::with(
                        "error.unexpected",
                        vec![("error", t.tr("reason.network_unavailable"))],
                    ));
                }
            }
            Err(FetchFailure::Status(code)) => {
                attempt += 1;
                if attempt >= retries.max(1) || matches!(code, 401 | 403 | 404 | 410) {
                    return Err(ScanError::with(
                        "error.unexpected",
                        vec![(
                            "error",
                            t.trf("reason.http_error", &[("code", code.to_string())]),
                        )],
                    ));
                }
                if code == 429 || code == 503 {
                    limiter.penalize((2u32.pow(attempt.min(6) as u32) as f64 * 2.0).min(60.0));
                }
                let delay = (2u32.pow(attempt.min(5) as u32) as f64).min(30.0) + jitter();
                events.log(
                    "warning",
                    t.trf(
                        "log.page_request_retry",
                        &[
                            (
                                "error",
                                t.trf("reason.http_error", &[("code", code.to_string())]),
                            ),
                            ("seconds", format!("{:.1}", delay)),
                        ],
                    ),
                );
                ctrl.sleep(delay)?;
            }
            Err(FetchFailure::Fatal(error)) => return Err(error),
        }
    }
}

// --------------------------------------------------------------- validation
/// Return the image extension from the first bytes, not from the file name.
pub fn sniff_image(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(".jpg");
    }
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(".png");
    }
    if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        return Some(".gif");
    }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return Some(".webp");
    }
    if head.len() >= 16 && &head[4..8] == b"ftyp" {
        let brands = &head[8..head.len().min(32)];
        if brands
            .windows(4)
            .any(|window| window == b"avif" || window == b"avis")
        {
            return Some(".avif");
        }
    }
    None
}

/// Validate an image file. Returns the detected extension, or a localized issue.
pub fn validate_image(path: &Path, deep: bool) -> Result<&'static str, ValidationIssue> {
    let size = fs::metadata(path)
        .map(|meta| meta.len())
        .map_err(|error| ValidationIssue::with("validate.corrupt", "error", error.to_string()))?;
    if size == 0 {
        return Err(ValidationIssue::new("validate.empty"));
    }
    let mut head = [0u8; 32];
    let read = {
        let mut file = fs::File::open(path).map_err(|error| {
            ValidationIssue::with("validate.corrupt", "error", error.to_string())
        })?;
        let mut total = 0usize;
        loop {
            match file.read(&mut head[total..]) {
                Ok(0) => break,
                Ok(count) => {
                    total += count;
                    if total >= head.len() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        total
    };
    let head = &head[..read];
    let Some(extension) = sniff_image(head) else {
        let first = head.iter().find(|byte| !byte.is_ascii_whitespace());
        if matches!(first, Some(b'<') | Some(b'{')) {
            return Err(ValidationIssue::new("validate.disguised"));
        }
        return Err(ValidationIssue::new("validate.bad_header"));
    };
    if size < MIN_BYTES {
        return Err(ValidationIssue::with(
            "validate.too_small",
            "size",
            size.to_string(),
        ));
    }
    if deep && extension != ".avif" {
        match ImageReader::open(path)
            .and_then(|reader| reader.with_guessed_format())
            .map_err(|error| error.to_string())
        {
            Ok(reader) => match reader.decode() {
                Ok(_) => {}
                Err(error) => {
                    let name = error.to_string();
                    let short = name
                        .split('(')
                        .next()
                        .unwrap_or("decode error")
                        .trim()
                        .to_string();
                    return Err(ValidationIssue::with("validate.corrupt", "error", short));
                }
            },
            Err(error) => return Err(ValidationIssue::with("validate.corrupt", "error", error)),
        }
    }
    Ok(extension)
}

/// Reuse a page downloaded by an earlier run so downloads can resume.
fn existing_valid(stem: &Path) -> Option<PathBuf> {
    let parent = stem.parent()?;
    let target = stem.file_name()?.to_string_lossy().to_string();
    let entries = fs::read_dir(parent).ok()?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        if !IMG_EXTS.contains(&format!(".{}", ext.to_ascii_lowercase()).as_str()) {
            continue;
        }
        if path
            .file_stem()
            .map(|value| value.to_string_lossy() == target)
            .unwrap_or(false)
        {
            candidates.push(path);
        }
    }
    candidates.sort();
    candidates
        .into_iter()
        .find(|path| validate_image(path, true).is_ok())
}

// ----------------------------------------------------------- image helpers
/// Rotate one image clockwise by 90/180/270 degrees, in place.
pub fn rotate_one(path: &Path, angle: u32) -> Result<(), ScanError> {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = match ext.as_str() {
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "png" => image::ImageFormat::Png,
        "webp" => image::ImageFormat::WebP,
        "gif" => image::ImageFormat::Gif,
        _ => {
            return Err(ScanError::with(
                "error.rotation_format",
                vec![("ext", format!(".{}", ext))],
            ))
        }
    };
    let image = ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| ScanError::with("error.unexpected", vec![("error", error.to_string())]))?
        .decode()
        .map_err(|error| ScanError::with("error.unexpected", vec![("error", error.to_string())]))?;
    let rotated = match angle % 360 {
        90 => image.rotate90(),
        180 => image.rotate180(),
        270 => image.rotate270(),
        _ => image,
    };
    let tmp = part_path(path);
    let result = (|| -> Result<(), String> {
        match format {
            image::ImageFormat::Jpeg => {
                let rgb = rotated.to_rgb8();
                let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
                let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 95);
                encoder.encode_image(&rgb).map_err(|e| e.to_string())?;
            }
            other => {
                rotated
                    .save_with_format(&tmp, other)
                    .map_err(|e| e.to_string())?;
            }
        }
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if let Err(message) = result {
        let _ = fs::remove_file(&tmp);
        return Err(ScanError::with(
            "error.unexpected",
            vec![("error", message)],
        ));
    }
    Ok(())
}

/// Grayscale, auto-contrast and fit to the exact screen size with white margins.
pub fn eink_process(path: &Path, size: (u32, u32)) -> Result<PathBuf, ScanError> {
    let (target_w, target_h) = size;
    let fail = |error: String| ScanError::with("error.unexpected", vec![("error", error)]);
    let reader = ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| fail(error.to_string()))?;
    let decoded = reader.decode().map_err(|error| fail(error.to_string()))?;
    let gray = decoded.to_luma8();
    let (mut low, mut high) = (255u8, 0u8);
    for pixel in gray.pixels() {
        low = low.min(pixel.0[0]);
        high = high.max(pixel.0[0]);
    }
    let mut contrasted = gray.clone();
    if high > low {
        let range = (high - low) as f32;
        for pixel in contrasted.pixels_mut() {
            let value = (((pixel.0[0] - low) as f32 / range) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
            pixel.0[0] = value;
        }
    }
    let (src_w, src_h) = (contrasted.width() as f32, contrasted.height() as f32);
    let scale = (target_w as f32 / src_w).min(target_h as f32 / src_h);
    let resized_w = ((src_w * scale).round() as u32).max(1);
    let resized_h = ((src_h * scale).round() as u32).max(1);
    let resized = imageops::resize(&contrasted, resized_w, resized_h, FilterType::Lanczos3);
    let mut canvas = DynamicImage::ImageLuma8(image::GrayImage::from_pixel(
        target_w,
        target_h,
        image::Luma([255u8]),
    ));
    let offset_x = ((target_w.saturating_sub(resized_w)) / 2) as i64;
    let offset_y = ((target_h.saturating_sub(resized_h)) / 2) as i64;
    imageops::replace(
        &mut canvas,
        &DynamicImage::ImageLuma8(resized),
        offset_x,
        offset_y,
    );
    let out = path.with_extension("jpg");
    let tmp = part_path(&out);
    let result = (|| -> Result<(), String> {
        let rgb = canvas.to_rgb8();
        let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 80);
        encoder.encode_image(&rgb).map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&tmp, &out).map_err(|e| e.to_string())
    })();
    if let Err(message) = result {
        let _ = fs::remove_file(&tmp);
        return Err(fail(message));
    }
    if out != path {
        let _ = fs::remove_file(path);
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Default)]
struct ProcessingState {
    #[serde(flatten)]
    entries: HashMap<String, String>,
}

fn load_state(folder: &Path) -> HashMap<String, String> {
    fs::read_to_string(folder.join(".state.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<HashMap<String, String>>(&text).ok())
        .unwrap_or_default()
}

fn save_state(folder: &Path, state: &HashMap<String, String>) {
    if let Ok(text) = serde_json::to_string(&ProcessingState {
        entries: state.clone(),
    }) {
        let _ = fs::write(folder.join(".state.json"), text);
    }
}

// ----------------------------------------------------------------- archives
pub fn make_cbz(files: &[PathBuf], out: &Path) -> Result<(), ScanError> {
    let fail = |error: String| ScanError::with("error.unexpected", vec![("error", error)]);
    let tmp = part_path(out);
    let result = (|| -> Result<(), String> {
        let file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut writer = zip::ZipWriter::new(file);
        let options =
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for path in files {
            let name = path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default();
            writer
                .start_file(name, options)
                .map_err(|e| e.to_string())?;
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            writer.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        writer.finish().map_err(|e| e.to_string())?;
        fs::rename(&tmp, out).map_err(|e| e.to_string())
    })();
    if let Err(message) = result {
        let _ = fs::remove_file(&tmp);
        return Err(fail(message));
    }
    Ok(())
}

pub fn archive_ok(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() < 100 {
        return false;
    }
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "cbz" {
        let Ok(file) = fs::File::open(path) else {
            return false;
        };
        let reader = std::io::BufReader::new(file);
        zip::ZipArchive::new(reader).is_ok()
    } else if ext == "pdf" {
        let mut head = [0u8; 5];
        match fs::File::open(path).and_then(|mut file| file.read_exact(&mut head)) {
            Ok(()) => &head == b"%PDF-",
            Err(_) => false,
        }
    } else {
        false
    }
}

// ----------------------------------------------------------------- workflow
#[derive(Clone, Debug)]
pub struct DownloadOptions {
    pub url: String,
    pub name: String,
    pub out_dir: PathBuf,
    pub render: bool,
    pub page_from: usize,
    pub page_to: usize,
    pub skip: HashSet<usize>,
    pub angle: u32,
    pub rotate_pages: HashSet<usize>,
    pub formats: Vec<String>,
    pub keep_images: bool,
    pub selector: Option<String>,
    pub workers: usize,
    pub retries: usize,
    /// Maximum image requests per second across all threads (0 = unlimited).
    pub rate: f64,
    pub eink: Option<(u32, u32)>,
    pub skip_existing: bool,
    pub allow_partial: bool,
}

impl DownloadOptions {
    pub fn new(url: &str, name: &str, out_dir: PathBuf) -> Self {
        DownloadOptions {
            url: url.to_string(),
            name: name.to_string(),
            out_dir,
            render: false,
            page_from: 1,
            page_to: 0,
            skip: HashSet::new(),
            angle: 0,
            rotate_pages: HashSet::new(),
            formats: Vec::new(),
            keep_images: false,
            selector: None,
            workers: 6,
            retries: 4,
            rate: 4.0,
            eink: None,
            skip_existing: true,
            allow_partial: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChapterResult {
    /// `ok`, `skipped` or `incomplete`.
    pub status: String,
    pub total: usize,
    pub saved: usize,
    pub missing: Vec<usize>,
    pub folder: PathBuf,
    pub archives: Vec<String>,
}

fn log_key(events: &dyn Events, t: &Translator, level: &str, key: &str, params: &[(&str, String)]) {
    events.log(level, t.trf(key, params));
}

enum TryResult {
    Saved(PathBuf),
    Network,
    Cancel,
    Fail {
        why: String,
        retry_after: Option<f64>,
        busy: bool,
        fatal: bool,
    },
}

fn try_image(
    client: &Client,
    url: &str,
    referer: &str,
    tmp: &Path,
    stem: &Path,
    ctrl: &Control,
    t: &Translator,
) -> TryResult {
    let fail = |why: String| TryResult::Fail {
        why,
        retry_after: None,
        busy: false,
        fatal: false,
    };
    let mut response: Response = match client
        .get(url)
        .header(REFERER, referer)
        .header(ACCEPT, "image/avif,image/webp,image/*,*/*;q=0.8")
        .timeout(Duration::from_secs(45))
        .send()
    {
        Ok(response) => response,
        Err(error) => {
            if error.is_timeout() || error.is_connect() {
                return TryResult::Network;
            }
            return fail(t.trf("reason.request_failed", &[("error", error.to_string())]));
        }
    };
    let code = response.status().as_u16();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if code == 429 || code == 503 || code >= 500 {
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<f64>().ok())
            .map(|seconds| seconds.clamp(0.0, 120.0));
        return TryResult::Fail {
            why: t.trf("reason.server_busy", &[("code", code.to_string())]),
            retry_after,
            busy: true,
            fatal: false,
        };
    }
    if code >= 400 {
        return TryResult::Fail {
            why: t.trf("reason.http", &[("code", code.to_string())]),
            retry_after: None,
            busy: false,
            fatal: code == 404 || code == 410,
        };
    }
    if content_type.contains("html")
        || content_type.starts_with("text/")
        || content_type.contains("json")
    {
        return fail(t.tr("reason.html_response"));
    }
    let expected = response.content_length();
    let mut file = match fs::File::create(tmp) {
        Ok(file) => file,
        Err(error) => return fail(t.trf("reason.request_failed", &[("error", error.to_string())])),
    };
    let mut size: u64 = 0;
    let mut buffer = [0u8; 65536];
    loop {
        if ctrl.checkpoint().is_err() {
            return TryResult::Cancel;
        }
        match response.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if let Err(error) = file.write_all(&buffer[..count]) {
                    return fail(t.trf("reason.request_failed", &[("error", error.to_string())]));
                }
                size += count as u64;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return TryResult::Network,
        }
    }
    drop(file);
    if let Some(expected_bytes) = expected {
        if size != expected_bytes {
            return fail(t.trf(
                "reason.incomplete",
                &[
                    ("size", size.to_string()),
                    ("expected", expected_bytes.to_string()),
                ],
            ));
        }
    }
    match validate_image(tmp, true) {
        Ok(extension) => {
            let final_path = stem.with_extension(extension.trim_start_matches('.'));
            match fs::rename(tmp, &final_path) {
                Ok(()) => TryResult::Saved(final_path),
                Err(error) => fail(t.trf("reason.request_failed", &[("error", error.to_string())])),
            }
        }
        Err(issue) => fail(issue.text(t)),
    }
}

/// Download one page image. Returns its path, or `None` after all retries failed.
#[allow(clippy::too_many_arguments)]
fn fetch_image(
    client: &Client,
    url: &str,
    referer: &str,
    stem: &Path,
    retries: usize,
    ctrl: &Control,
    limiter: &RateLimiter,
    events: &dyn Events,
    t: &Translator,
) -> Result<Option<PathBuf>, ScanError> {
    if let Some(reused) = existing_valid(stem) {
        return Ok(Some(reused));
    }
    let tmp = stem.with_extension("part");
    let fallback_name = stem
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let name: String = url
        .split('?')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .filter(|segment| !segment.is_empty())
        .map(|segment| segment.chars().take(40).collect())
        .unwrap_or(fallback_name);
    let retries = retries.max(1);
    let mut attempt = 0usize;
    let mut drops = 0usize;

    loop {
        ctrl.checkpoint()?;
        limiter.wait(ctrl)?;
        let outcome = try_image(client, url, referer, &tmp, stem, ctrl, t);
        match outcome {
            TryResult::Saved(path) => return Ok(Some(path)),
            TryResult::Cancel => {
                let _ = fs::remove_file(&tmp);
                return Err(cancelled_error());
            }
            TryResult::Network => {
                let _ = fs::remove_file(&tmp);
                drops += 1;
                if drops <= 20 && wait_for_network(url, ctrl, events, t, 1800.0) {
                    continue; // network is back: retry without using up an attempt
                }
                return fail_image(
                    attempt,
                    retries,
                    &tmp,
                    &name,
                    t,
                    events,
                    t.tr("reason.network_unavailable"),
                );
            }
            TryResult::Fail {
                why,
                retry_after,
                busy,
                fatal,
            } => {
                let _ = fs::remove_file(&tmp);
                if busy {
                    let delay = retry_after.unwrap_or_else(|| {
                        (2u32.pow((attempt + 1).min(5) as u32) as f64).min(30.0)
                    });
                    limiter.penalize(delay);
                }
                attempt += 1;
                if fatal {
                    attempt = retries;
                }
                if attempt >= retries {
                    events.log(
                        "error",
                        t.trf(
                            "log.image_failed",
                            &[("name", name.clone()), ("error", why)],
                        ),
                    );
                    return Ok(None);
                }
                let delay = (2u32.pow(attempt.min(5) as u32) as f64).min(30.0) + jitter();
                events.log(
                    "warning",
                    t.trf(
                        "log.image_retry",
                        &[
                            ("name", name.clone()),
                            ("error", why),
                            ("seconds", format!("{:.1}", delay)),
                        ],
                    ),
                );
                ctrl.sleep(delay)?;
            }
        }
    }
}

fn fail_image(
    attempt: usize,
    retries: usize,
    _tmp: &Path,
    name: &str,
    t: &Translator,
    events: &dyn Events,
    why: String,
) -> Result<Option<PathBuf>, ScanError> {
    let _ = attempt;
    let _ = retries;
    events.log(
        "error",
        t.trf(
            "log.image_failed",
            &[("name", name.to_string()), ("error", why)],
        ),
    );
    Ok(None)
}

/// Download one chapter and optionally package it.
///
/// Returns `status = "ok"` when every page was saved and every requested
/// archive exists, `"skipped"` when a valid earlier result was reused, and
/// `"incomplete"` when pages or archives are missing.
pub fn download_chapter(
    options: &DownloadOptions,
    events: &dyn Events,
    t: &Translator,
) -> Result<ChapterResult, ScanError> {
    let ctrl = Control::new();
    download_chapter_with_control(options, &ctrl, events, t)
}

/// Same as [`download_chapter`], but driven by a caller-owned [`Control`] so
/// that another thread can pause, resume or cancel the run.
pub fn download_chapter_with_control(
    options: &DownloadOptions,
    control: &Control,
    events: &dyn Events,
    t: &Translator,
) -> Result<ChapterResult, ScanError> {
    let mut formats: Vec<String> = Vec::new();
    for format in &options.formats {
        let key = format.to_lowercase();
        if key != "cbz" && key != "pdf" {
            return Err(ScanError::with(
                "error.unsupported_format",
                vec![("fmt", format.clone())],
            ));
        }
        if !formats.contains(&key) {
            formats.push(key);
        }
    }

    let folder = options.out_dir.join(&options.name);
    let parent = folder
        .parent()
        .map(|path| path.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let archives: Vec<PathBuf> = formats
        .iter()
        .map(|format| parent.join(format!("{}.{}", options.name, format)))
        .collect();
    let skipped = |archives: &[PathBuf]| ChapterResult {
        status: "skipped".to_string(),
        total: 0,
        saved: 0,
        missing: Vec::new(),
        folder: folder.clone(),
        archives: archives
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
    };

    // Resume: the chapter already finished on a previous run.
    if options.skip_existing {
        if !archives.is_empty() && archives.iter().all(|path| archive_ok(path)) {
            events.log("info", t.tr("log.chapter_skipped"));
            return Ok(skipped(&archives));
        }
        if archives.is_empty() && folder.join(".complete").exists() {
            events.log("info", t.tr("log.chapter_skipped"));
            return Ok(skipped(&[]));
        }
    }

    control.checkpoint()?;
    let ctrl = control.clone();
    let limiter = RateLimiter::new(options.rate);
    let client = make_client()
        .map_err(|error| ScanError::with("error.unexpected", vec![("error", error)]))?;

    ctrl.checkpoint()?;
    events.log("info", t.tr("log.fetching_page"));
    let html = fetch_page(
        &client,
        &options.url,
        options.render,
        &ctrl,
        &limiter,
        options.retries,
        events,
        t,
    )?;
    let urls = find_images(&html, &options.url, options.selector.as_deref())?;
    if urls.is_empty() {
        return Err(ScanError::new("error.no_images"));
    }
    let total = urls.len();
    events.total(total);
    log_key(
        events,
        t,
        "info",
        "log.images_found",
        &[("count", total.to_string())],
    );

    let first = options.page_from.max(1);
    let last = if options.page_to == 0 {
        total
    } else {
        options.page_to.min(total)
    };
    if first > last {
        return Err(ScanError::with(
            "error.invalid_page_range",
            vec![("total", total.to_string())],
        ));
    }
    let pages: Vec<(usize, String)> = (first..=last)
        .filter(|index| !options.skip.contains(index))
        .map(|index| (index, urls[index - 1].clone()))
        .collect();
    if pages.is_empty() {
        return Err(ScanError::new("error.no_pages"));
    }

    fs::create_dir_all(&folder)
        .map_err(|error| ScanError::with("error.unexpected", vec![("error", error.to_string())]))?;
    let width = total.to_string().len().max(3);
    let stems: HashMap<usize, PathBuf> = pages
        .iter()
        .map(|(index, _)| {
            (
                *index,
                folder.join(format!("{:0width$}", index, width = width)),
            )
        })
        .collect();

    // Concurrent download (rate-limited, pausable, cancellable).
    events.log(
        "info",
        t.trf(
            "log.downloading",
            &[
                ("count", pages.len().to_string()),
                ("total", total.to_string()),
            ],
        ),
    );
    let queue: Mutex<std::collections::VecDeque<(usize, String)>> =
        Mutex::new(pages.iter().cloned().collect());
    let results: Mutex<Vec<(usize, Option<PathBuf>)>> = Mutex::new(Vec::new());
    let done = AtomicUsize::new(0);
    let abort = AtomicBool::new(false);
    let worker_count = options.workers.max(1).min(pages.len());
    let page_count = pages.len();

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| loop {
                if abort.load(Ordering::SeqCst) {
                    break;
                }
                let job = queue.lock().unwrap().pop_front();
                let Some((index, image_url)) = job else {
                    break;
                };
                let Some(stem) = stems.get(&index) else {
                    continue;
                };
                match fetch_image(
                    &client,
                    &image_url,
                    &options.url,
                    stem,
                    options.retries,
                    &ctrl,
                    &limiter,
                    events,
                    t,
                ) {
                    Ok(path) => results.lock().unwrap().push((index, path)),
                    Err(_) => {
                        abort.store(true, Ordering::SeqCst);
                        break;
                    }
                }
                let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
                events.progress(finished, page_count);
            });
        }
    });
    if ctrl.is_cancelled() {
        return Err(cancelled_error());
    }

    let mut items: HashMap<usize, PathBuf> = HashMap::new();
    let mut missing: Vec<usize> = Vec::new();
    for (index, path) in results.into_inner().unwrap() {
        match path {
            Some(path) => {
                items.insert(index, path);
            }
            None => missing.push(index),
        }
    }

    // Rotation / E-Ink: each page remembers what was already applied.
    if (options.angle != 0 || options.eink.is_some()) && !items.is_empty() {
        events.log("info", t.tr("log.processing"));
        let mut state = load_state(&folder);
        let eink_spec = match options.eink {
            Some((width, height)) => format!("{}x{}", width, height),
            None => "-".to_string(),
        };
        let mut ordered: Vec<usize> = items.keys().copied().collect();
        ordered.sort_unstable();
        for page in ordered {
            ctrl.checkpoint()?;
            let Some(current) = items.get(&page).cloned() else {
                continue;
            };
            let rotate = options.angle != 0
                && (options.rotate_pages.is_empty() || options.rotate_pages.contains(&page));
            let rotation = if rotate { options.angle } else { 0 };
            let signature = format!("r{}|e{}", rotation, eink_spec);
            let state_key = current
                .file_stem()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default();
            if state
                .get(&state_key)
                .map(|value| *value == signature)
                .unwrap_or(false)
            {
                continue;
            }
            let processed = (|| -> Result<PathBuf, ScanError> {
                let mut path = current.clone();
                if rotation != 0 {
                    rotate_one(&path, rotation)?;
                }
                if let Some(size) = options.eink {
                    path = eink_process(&path, size)?;
                }
                Ok(path)
            })();
            match processed {
                Ok(path) => {
                    let new_key = path
                        .file_stem()
                        .map(|value| value.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if new_key != state_key {
                        state.remove(&state_key);
                    }
                    state.insert(new_key, signature);
                    items.insert(page, path);
                }
                Err(error) => {
                    events.log(
                        "warning",
                        t.trf(
                            "log.process_failed",
                            &[("page", page.to_string()), ("error", error.localized(t))],
                        ),
                    );
                }
            }
        }
        save_state(&folder, &state);
    }

    // Final integrity check, right before packing.
    events.log("info", t.tr("log.verifying"));
    let mut ordered_pages: Vec<usize> = items.keys().copied().collect();
    ordered_pages.sort_unstable();
    let mut files: Vec<PathBuf> = Vec::new();
    for page in ordered_pages {
        let Some(path) = items.get(&page).cloned() else {
            continue;
        };
        match validate_image(&path, false) {
            Ok(_) => files.push(path),
            Err(issue) => {
                events.log(
                    "warning",
                    t.trf(
                        "log.page_discarded",
                        &[("page", page.to_string()), ("reason", issue.text(t))],
                    ),
                );
                let _ = fs::remove_file(&path);
                missing.push(page);
            }
        }
    }
    missing.sort_unstable();
    missing.dedup();
    if files.is_empty() {
        return Err(ScanError::new("error.no_valid_images"));
    }
    // The preview callback reads the files synchronously: the loose folder may
    // be removed right after packaging when keep_images is false.
    events.preview(&options.name, &files);

    let complete = missing.is_empty();
    if !complete {
        events.log(
            "warning",
            t.trf(
                "log.missing_pages",
                &[
                    ("count", missing.len().to_string()),
                    (
                        "pages",
                        missing
                            .iter()
                            .map(|page| page.to_string())
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                ],
            ),
        );
        if !options.allow_partial {
            events.log("warning", t.tr("log.incomplete_no_archive"));
            return Ok(ChapterResult {
                status: "incomplete".to_string(),
                total,
                saved: files.len(),
                missing,
                folder,
                archives: Vec::new(),
            });
        }
    }

    let mut created: Vec<String> = Vec::new();
    let mut created_formats: Vec<String> = Vec::new();
    for format in &formats {
        if format == "cbz" {
            events.log("info", t.tr("log.creating_cbz"));
            let destination = parent.join(format!("{}.cbz", options.name));
            make_cbz(&files, &destination)?;
            created.push(destination.to_string_lossy().to_string());
            created_formats.push(format.clone());
            events.log(
                "success",
                t.trf(
                    "log.cbz_saved",
                    &[("path", destination.to_string_lossy().to_string())],
                ),
            );
        } else if format == "pdf" {
            events.log("info", t.tr("log.creating_pdf"));
            let destination = parent.join(format!("{}.pdf", options.name));
            let made = write_pdf(&files, &destination, &mut |file_name, error| {
                events.log(
                    "warning",
                    t.trf(
                        "log.pdf_skipped",
                        &[("name", file_name.to_string()), ("error", error)],
                    ),
                );
            });
            if made {
                created.push(destination.to_string_lossy().to_string());
                created_formats.push(format.clone());
                events.log(
                    "success",
                    t.trf(
                        "log.pdf_saved",
                        &[("path", destination.to_string_lossy().to_string())],
                    ),
                );
            } else {
                events.log("warning", t.tr("log.pdf_empty"));
            }
        }
    }

    // Only remove the source images when every requested archive really exists.
    let packaged = created_formats.len() == formats.len();
    let ok = complete && packaged;
    if ok {
        if !formats.is_empty() && !options.keep_images {
            let _ = fs::remove_dir_all(&folder);
        } else if formats.is_empty() {
            let _ = fs::write(folder.join(".complete"), "ok");
        }
        events.log(
            "success",
            t.trf(
                "log.chapter_complete",
                &[
                    ("saved", files.len().to_string()),
                    ("total", total.to_string()),
                    ("folder", parent.to_string_lossy().to_string()),
                ],
            ),
        );
    }

    Ok(ChapterResult {
        status: if ok {
            "ok".to_string()
        } else {
            "incomplete".to_string()
        },
        total,
        saved: files.len(),
        missing,
        folder,
        archives: created,
    })
}

//! Native desktop interface (egui / eframe) for ScanX.
//!
//! The window is a thin layer over the same engine as the command line: a
//! worker thread runs [`crate::core::download_chapter_with_control`] and sends
//! UI events through a channel, while the window stays responsive (pause,
//! resume, cancel, switching language or theme, opening a CBZ file).

mod fonts;
mod form;
mod reader;
mod widgets;

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, Context, Layout, Rect, RichText, Stroke, Ui,
};

use crate::core::{Control, DownloadOptions, Events};
use crate::i18n::{contains_arabic, shape_display, Translator, LANGUAGES};
use crate::settings::Settings;
use crate::themes::{theme, Theme, ThemeKey, THEME_ORDER};
use crate::update::{self, ReleaseInfo};
use reader::Reader;

/// Translate and shape text for display (Arabic needs shaping and bidi).
pub(crate) fn sh(text: &str) -> String {
    shape_display(text)
}

/// Draw text that may contain Arabic and is allowed to wrap.
///
/// egui breaks lines itself only at spaces, on the string it is given. Handing
/// it an already reordered paragraph would wrap in visual order (so the lines
/// of an Arabic paragraph would appear bottom-to-top). Instead the words are
/// wrapped here in logical order first and each line is shaped and reordered
/// on its own. Text without Arabic is drawn as one ordinary label, exactly as
/// before.
pub(crate) fn sh_wrap(ui: &mut Ui, text: &str, size: f32, color: Color32, max_width: f32) {
    if !contains_arabic(text) {
        ui.label(RichText::new(text.to_string()).size(size).color(color));
        return;
    }
    let font = egui::FontId::proportional(size);
    let limit = if max_width.is_finite() {
        max_width.max(40.0)
    } else {
        240.0
    };
    let lines: Vec<String> = {
        let measure = |piece: &str| -> f32 {
            ui.fonts(|fonts| {
                fonts
                    .layout_no_wrap(piece.to_string(), font.clone(), Color32::PLACEHOLDER)
                    .size()
                    .x
            })
        };
        let space = measure(" ");
        let mut lines: Vec<String> = Vec::new();
        for paragraph in text.split('\n') {
            let mut current = String::new();
            let mut width = 0.0_f32;
            for word in paragraph.split(' ') {
                let word_width = measure(word);
                if current.is_empty() {
                    current.push_str(word);
                    width = word_width;
                } else if width + space + word_width <= limit {
                    current.push(' ');
                    current.push_str(word);
                    width += space + word_width;
                } else {
                    lines.push(std::mem::take(&mut current));
                    current.push_str(word);
                    width = word_width;
                }
            }
            lines.push(current);
        }
        lines
    };
    for line in lines {
        ui.label(RichText::new(sh(&line)).size(size).color(color));
    }
}

/// Width for a widget that should fill the current line.
///
/// Always finite and positive: egui 0.29 turns an infinite widget width into
/// `inf - inf = NaN` in the scrollbar maths, and a widget rectangle containing
/// NaN crashes the hit test (upstream egui issue #6756).
pub(crate) fn fill_width(ui: &Ui) -> f32 {
    let width = ui.available_width();
    if width.is_finite() {
        width.max(40.0)
    } else {
        240.0
    }
}

/// A horizontal row, mirrored when the interface is right-to-left.
pub(crate) fn row(ui: &mut Ui, rtl: bool, add: impl FnOnce(&mut Ui)) {
    if rtl {
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    } else {
        ui.horizontal(add);
    }
}

/// A vertical column, right-aligned when the interface is right-to-left.
pub(crate) fn col(ui: &mut Ui, rtl: bool, add: impl FnOnce(&mut Ui)) {
    if rtl {
        ui.with_layout(Layout::top_down(Align::Max), add);
    } else {
        ui.vertical(add);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Download,
    Advanced,
}

#[derive(Default)]
pub(crate) struct Form {
    pub url: String,
    pub series: String,
    pub chapters: String,
    pub page_from: String,
    pub page_to: String,
    pub skip: String,
    pub format: form::OutputFormat,
    pub keep_images: bool,
    pub rotate: u32,
    pub rotate_pages: String,
    pub render: bool,
    pub out: String,
    pub workers: String,
    pub rate: String,
    pub retries: String,
    pub skip_existing: bool,
    pub allow_partial: bool,
    pub eink_choice: usize,
    pub eink_custom: String,
    pub cbz_path: String,
}

impl Form {
    fn new() -> Self {
        Form {
            format: form::OutputFormat::Cbz,
            keep_images: false,
            skip_existing: true,
            page_from: "1".to_string(),
            page_to: "0".to_string(),
            out: "downloads".to_string(),
            workers: "6".to_string(),
            rate: "4".to_string(),
            retries: "4".to_string(),
            ..Default::default()
        }
    }
}

/// In-app folder chooser (no native dialog dependency).
pub(crate) struct Picker {
    pub current: PathBuf,
    pub entries: Vec<PathBuf>,
    pub error: Option<String>,
}

impl Picker {
    pub fn open(start: &str) -> Self {
        let mut picker = Picker {
            current: PathBuf::new(),
            entries: Vec::new(),
            error: None,
        };
        picker.go_to(PathBuf::from(if start.trim().is_empty() {
            "."
        } else {
            start.trim()
        }));
        picker
    }

    pub fn go_to(&mut self, dir: PathBuf) {
        let dir = dir.canonicalize().unwrap_or(dir);
        let mut entries: Vec<PathBuf> = Vec::new();
        match std::fs::read_dir(&dir) {
            Ok(read) => {
                for entry in read.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if !name.starts_with('.') {
                            entries.push(path);
                        }
                    }
                }
                entries.sort_by_key(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_lowercase())
                });
                self.error = None;
            }
            Err(error) => {
                self.error = Some(error.to_string());
            }
        }
        self.entries = entries;
        self.current = dir;
    }
}

pub(crate) struct Outcome {
    pub ok: usize,
    pub skipped: usize,
    pub incomplete: usize,
    pub failed: usize,
    pub cancelled: bool,
    pub folder: String,
}

pub(crate) enum UiEvent {
    Log(String, String),
    Total(usize),
    Progress(usize, usize),
    Chapter(usize, usize, String),
    Preview(String, Vec<ColorImage>),
    Finished(Outcome),
}

struct GuiSink {
    tx: Sender<UiEvent>,
}

impl Events for GuiSink {
    fn log(&self, level: &str, message: String) {
        let _ = self.tx.send(UiEvent::Log(level.to_string(), message));
    }

    fn total(&self, count: usize) {
        let _ = self.tx.send(UiEvent::Total(count));
    }

    fn progress(&self, current: usize, total: usize) {
        let _ = self.tx.send(UiEvent::Progress(current, total));
    }

    fn preview(&self, name: &str, pages: &[PathBuf]) {
        // The callback is synchronous: the loose images still exist here.
        let mut images: Vec<ColorImage> = Vec::new();
        for path in pages {
            if let Some(image) = reader::decode_file(path) {
                images.push(image);
            }
        }
        if !images.is_empty() {
            let _ = self.tx.send(UiEvent::Preview(name.to_string(), images));
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Status {
    Idle,
    Running,
    Paused,
    Cancelling,
    Text(String),
}

pub struct ScanxApp {
    pub(crate) t: Translator,
    pub(crate) theme_key: ThemeKey,
    applied_theme: Option<ThemeKey>,
    pub(crate) tab: Tab,
    pub(crate) form: Form,
    pending_lang: Option<String>,
    pub(crate) running: bool,
    paused: bool,
    control: Option<Control>,
    rx: Option<Receiver<UiEvent>>,
    logs: Vec<(String, String)>,
    scroll_log: bool,
    status: Status,
    status_error: bool,
    pages_total: usize,
    progress: (usize, usize),
    chapter: Option<(usize, usize, String)>,
    pub(crate) reader: Reader,
    pub(crate) page_mode: u8,
    pub(crate) manga: bool,
    pub(crate) eink_choices: Vec<(String, Option<String>)>,
    pub(crate) picker: Option<Picker>,
    show_exit_confirm: bool,
    allow_close: bool,
    pending_open: Option<PathBuf>,
    update_rx: Option<Receiver<ReleaseInfo>>,
    update: Option<ReleaseInfo>,
    show_update: bool,
}

impl ScanxApp {
    fn new(cc: &eframe::CreationContext<'_>, locale: &str, theme_key: ThemeKey) -> Self {
        fonts::install(&cc.egui_ctx);
        let mut app = Self::with_locale(locale);
        app.theme_key = theme_key;
        app.apply_theme(&cc.egui_ctx);
        app.spawn_update_check(cc.egui_ctx.clone());
        app
    }

    /// Build the app state without a window, so tests can drive [`Self::ui`]
    /// through a headless egui context.
    pub(crate) fn with_locale(locale: &str) -> Self {
        let t = Translator::new(locale);
        let choices = crate::core::eink_choices(&t);
        let mut logs = Vec::new();
        logs.push(("info".to_string(), t.tr("gui.log_ready")));
        ScanxApp {
            t,
            theme_key: ThemeKey::Light,
            applied_theme: None,
            tab: Tab::Download,
            form: Form::new(),
            pending_lang: None,
            running: false,
            paused: false,
            control: None,
            rx: None,
            logs,
            scroll_log: true,
            status: Status::Idle,
            status_error: false,
            pages_total: 0,
            progress: (0, 0),
            chapter: None,
            reader: Reader::new(),
            page_mode: 1,
            manga: false,
            eink_choices: choices,
            picker: None,
            show_exit_confirm: false,
            allow_close: false,
            pending_open: None,
            update_rx: None,
            update: None,
            show_update: false,
        }
    }

    /// Ask GitHub for the latest release on a worker thread, once the window
    /// is up. Offline, rate-limited or slow networks simply produce nothing.
    fn spawn_update_check(&mut self, ctx: Context) {
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        std::thread::spawn(move || {
            // Not urgent: let the window show and settle first.
            std::thread::sleep(Duration::from_secs(3));
            if let Some(release) = update::fetch_latest(Duration::from_secs(10)) {
                if update::is_newer(&release.version, env!("CARGO_PKG_VERSION"))
                    && tx.send(release).is_ok()
                {
                    ctx.request_repaint();
                }
            }
        });
    }

    fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(release) => {
                self.update = Some(release);
                self.show_update = true;
                self.update_rx = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.update_rx = None,
        }
    }

    /// Write the language and theme currently in use to `config.json`.
    fn save_settings(&self) {
        let settings = Settings {
            language: Some(
                self.pending_lang
                    .clone()
                    .unwrap_or_else(|| self.t.locale.clone()),
            ),
            theme: self.theme_key,
        };
        // Settings are a convenience: a read-only disk must never stop ScanX.
        let _ = settings.save();
    }

    pub(crate) fn rtl(&self) -> bool {
        self.t.rtl
    }

    pub(crate) fn label(&self, key: &str) -> String {
        sh(&self.t.tr(key))
    }

    pub(crate) fn label_with(&self, key: &str, params: &[(&str, String)]) -> String {
        sh(&self.t.trf(key, params))
    }

    fn apply_theme(&mut self, ctx: &Context) {
        let palette = theme(self.theme_key);
        let dark = self.theme_key.is_dark();
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.override_text_color = Some(palette.text);
        visuals.panel_fill = palette.bg;
        visuals.window_fill = palette.surface;
        visuals.window_stroke = Stroke::new(1.0_f32, palette.border);
        visuals.extreme_bg_color = palette.field;
        visuals.faint_bg_color = palette.surface_alt;
        visuals.hyperlink_color = palette.accent;
        visuals.selection.bg_fill = palette.accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0_f32, palette.accent);
        {
            let w = &mut visuals.widgets;
            w.noninteractive.bg_fill = palette.surface;
            w.noninteractive.weak_bg_fill = palette.surface;
            w.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.border);
            w.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text);
            w.inactive.bg_fill = palette.surface_alt;
            w.inactive.weak_bg_fill = palette.surface_alt;
            w.inactive.bg_stroke = Stroke::new(1.0_f32, palette.border);
            w.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text);
            w.hovered.bg_fill = palette.accent.gamma_multiply(0.22);
            w.hovered.weak_bg_fill = palette.accent.gamma_multiply(0.22);
            w.hovered.bg_stroke = Stroke::new(1.0_f32, palette.accent);
            w.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text);
            w.active.bg_fill = palette.accent.gamma_multiply(0.38);
            w.active.weak_bg_fill = palette.accent.gamma_multiply(0.38);
            w.active.bg_stroke = Stroke::new(1.0_f32, palette.accent);
            w.active.fg_stroke = Stroke::new(1.0_f32, palette.text);
            w.open.bg_fill = palette.surface_alt;
            w.open.weak_bg_fill = palette.surface_alt;
            w.open.bg_stroke = Stroke::new(1.0_f32, palette.accent);
            w.open.fg_stroke = Stroke::new(1.0_f32, palette.text);
        }
        let mut style = (*ctx.style()).clone();
        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(19.0));
        ctx.set_style(style);
        self.applied_theme = Some(self.theme_key);
    }

    fn set_language(&mut self, ctx: &Context, code: &str) {
        self.t = Translator::new(code);
        let selected = self
            .eink_choices
            .get(self.form.eink_choice)
            .and_then(|(_, key)| key.clone());
        self.eink_choices = crate::core::eink_choices(&self.t);
        self.form.eink_choice = self
            .eink_choices
            .iter()
            .position(|(_, key)| *key == selected)
            .unwrap_or(0);
        // The OS draws the title bar itself (with its own shaping and bidi),
        // so it must receive plain logical text, never presentation forms.
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.t.tr("gui.window_title")));
    }

    pub(crate) fn push_log(&mut self, level: &str, message: String) {
        self.logs.push((level.to_string(), message));
        if self.logs.len() > 3000 {
            let overflow = self.logs.len() - 3000;
            self.logs.drain(0..overflow);
        }
        self.scroll_log = true;
    }

    fn set_status_text(&mut self, text: String, error: bool) {
        self.status = Status::Text(text);
        self.status_error = error;
    }

    // ------------------------------------------------------------- events
    fn poll_events(&mut self, ctx: &Context) {
        let mut events: Vec<UiEvent> = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                events.push(event);
                if events.len() >= 400 {
                    break;
                }
            }
        }
        for event in events {
            match event {
                UiEvent::Log(level, message) => self.push_log(&level, message),
                UiEvent::Total(count) => {
                    self.pages_total = count;
                }
                UiEvent::Progress(current, total) => {
                    self.progress = (current, total);
                }
                UiEvent::Chapter(index, count, name) => {
                    self.chapter = Some((index, count, name));
                    self.progress = (0, 0);
                    self.pages_total = 0;
                }
                UiEvent::Preview(name, pages) => {
                    self.reader.set(name, pages);
                }
                UiEvent::Finished(outcome) => self.finish(outcome),
            }
        }
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        self.running = false;
        self.paused = false;
        self.control = None;
        if outcome.cancelled {
            self.push_log("warning", self.t.tr("gui.log_cancelled"));
            self.set_status_text(self.t.tr("gui.status_cancelled"), false);
            return;
        }
        let mut parts: Vec<String> = Vec::new();
        if outcome.ok > 0 {
            parts.push(
                self.t
                    .trf("gui.summary_done", &[("count", outcome.ok.to_string())]),
            );
        }
        if outcome.skipped > 0 {
            parts.push(self.t.trf(
                "gui.summary_skipped",
                &[("count", outcome.skipped.to_string())],
            ));
        }
        if outcome.incomplete > 0 {
            parts.push(self.t.trf(
                "gui.summary_incomplete",
                &[("count", outcome.incomplete.to_string())],
            ));
        }
        if parts.is_empty() {
            // Every chapter failed: the errors are already in the log.
            let text = self
                .t
                .trf("gui.status_error", &[("error", self.t.tr("common.error"))]);
            self.set_status_text(text, true);
            return;
        }
        let summary = parts.join(", ");
        let text = self.t.trf(
            "gui.status_done",
            &[("summary", summary), ("folder", outcome.folder)],
        );
        self.set_status_text(text, outcome.failed > 0 || outcome.incomplete > 0);
    }

    // ----------------------------------------------------------- actions
    pub(crate) fn start(&mut self, ctx: &Context) {
        if self.running {
            self.push_log("warning", self.t.tr("gui.log_busy"));
            return;
        }
        let request = match form::build_request(&self.form, &self.eink_choices, &self.t) {
            Ok(request) => request,
            Err(message) => {
                self.push_log(
                    "error",
                    self.t
                        .trf("gui.log_invalid_input", &[("error", message.clone())]),
                );
                self.set_status_text(message, true);
                return;
            }
        };

        let (tx, rx) = channel::<UiEvent>();
        let control = Control::new();
        self.rx = Some(rx);
        self.control = Some(control.clone());
        self.running = true;
        self.paused = false;
        self.status = Status::Running;
        self.status_error = false;
        self.progress = (0, 0);
        self.pages_total = 0;
        self.chapter = None;
        self.push_log(
            "info",
            self.t.trf(
                "gui.log_started",
                &[("count", request.jobs.len().to_string())],
            ),
        );

        let t = self.t.clone();
        let worker_ctx = ctx.clone();
        let jobs = request.jobs;
        let out_dir = request.out_dir;
        let sink = GuiSink { tx: tx.clone() };
        std::thread::spawn(move || {
            let mut outcome = Outcome {
                ok: 0,
                skipped: 0,
                incomplete: 0,
                failed: 0,
                cancelled: false,
                folder: out_dir.to_string_lossy().to_string(),
            };
            let total = jobs.len();
            for (position, job) in jobs.iter().enumerate() {
                if control.is_cancelled() {
                    outcome.cancelled = true;
                    break;
                }
                let _ = tx.send(UiEvent::Chapter(position + 1, total, job.name.clone()));
                sink.log(
                    "info",
                    t.trf(
                        "gui.log_chapter_count",
                        &[
                            ("index", (position + 1).to_string()),
                            ("count", total.to_string()),
                            ("name", job.name.clone()),
                        ],
                    ),
                );
                let mut options = DownloadOptions::new(&job.url, &job.name, out_dir.clone());
                options.render = request.render;
                options.formats = request.formats.clone();
                options.keep_images = request.keep_images;
                options.page_from = request.page_from;
                options.page_to = request.page_to;
                options.skip = request.skip.clone();
                options.angle = request.rotate;
                options.rotate_pages = request.rotate_pages.clone();
                options.workers = request.workers;
                options.retries = request.retries;
                options.rate = request.rate;
                options.eink = request.eink;
                options.skip_existing = request.skip_existing;
                options.allow_partial = request.allow_partial;

                match crate::core::download_chapter_with_control(&options, &control, &sink, &t) {
                    Ok(result) => match result.status.as_str() {
                        "ok" => outcome.ok += 1,
                        "skipped" => outcome.skipped += 1,
                        _ => outcome.incomplete += 1,
                    },
                    Err(error) if error.is_cancelled() => {
                        outcome.cancelled = true;
                        break;
                    }
                    Err(error) => {
                        outcome.failed += 1;
                        sink.log(
                            "error",
                            t.trf("gui.status_error", &[("error", error.localized(&t))]),
                        );
                    }
                }
            }
            let _ = tx.send(UiEvent::Finished(outcome));
            worker_ctx.request_repaint();
        });
    }

    fn toggle_pause(&mut self) {
        let Some(control) = &self.control else {
            return;
        };
        if self.paused {
            control.resume();
            self.paused = false;
            self.push_log("info", self.t.tr("gui.status_resuming"));
        } else {
            control.pause();
            self.paused = true;
        }
    }

    fn cancel(&mut self) {
        if let Some(control) = &self.control {
            control.cancel();
        }
        self.status = Status::Cancelling;
    }

    pub(crate) fn open_cbz_path(&mut self, path: PathBuf) {
        match reader::load_cbz(&path) {
            Ok((title, pages)) => {
                if pages.is_empty() {
                    self.push_log("warning", self.t.tr("gui.reader_no_images"));
                } else {
                    self.reader.set(title, pages);
                    self.push_log("info", self.t.tr("gui.reader_opened"));
                }
            }
            Err(error) => {
                self.push_log(
                    "error",
                    self.t.trf("gui.reader_open_error", &[("error", error)]),
                );
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let mut chosen: Option<PathBuf> = None;
        for file in dropped {
            if let Some(path) = file.path {
                let is_cbz = path
                    .extension()
                    .map(|ext| ext.to_string_lossy().eq_ignore_ascii_case("cbz"))
                    .unwrap_or(false);
                if is_cbz {
                    chosen = Some(path);
                } else if path.is_dir() {
                    self.form.out = path.to_string_lossy().to_string();
                }
            }
        }
        if let Some(path) = chosen {
            self.form.cbz_path = path.to_string_lossy().to_string();
            self.pending_open = Some(path);
        }
    }

    // ------------------------------------------------------------- panels
    fn top_panel(&mut self, ctx: &Context, pal: &Theme) {
        let rtl = self.rtl();
        let subtitle = self.label("gui.header_subtitle");
        let lang_label = self.label("common.language");
        let theme_label = self.label("common.theme");
        let lang_tip = self.label("gui.language_tip");
        let theme_tip = self.label("gui.theme_tip");
        let title = "ScanX".to_string();
        let mut chosen_lang: Option<String> = None;
        let mut chosen_theme: Option<ThemeKey> = None;
        let frame = egui::Frame::none()
            .fill(pal.header)
            .inner_margin(egui::Margin::symmetric(16.0, 10.0))
            .stroke(Stroke::new(1.0_f32, pal.border));
        egui::TopBottomPanel::top("scanx_top")
            .frame(frame)
            .show(ctx, |ui| {
                row(ui, rtl, |ui| {
                    col(ui, rtl, |ui| {
                        ui.label(RichText::new(title).size(22.0).strong().color(pal.accent));
                        ui.label(RichText::new(subtitle).size(12.5).color(pal.muted));
                    });
                    let inner = if rtl {
                        Layout::left_to_right(Align::Center)
                    } else {
                        Layout::right_to_left(Align::Center)
                    };
                    ui.with_layout(inner, |ui| {
                        let current_theme = self.label(self.theme_key.label_key());
                        egui::ComboBox::from_id_salt("scanx_theme")
                            .selected_text(current_theme)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for key in THEME_ORDER {
                                    let text = sh(&self.t.tr(key.label_key()));
                                    if ui.selectable_label(self.theme_key == key, text).clicked() {
                                        chosen_theme = Some(key);
                                    }
                                }
                            })
                            .response
                            .on_hover_text(theme_tip);
                        ui.label(RichText::new(theme_label).color(pal.muted));
                        ui.add_space(6.0);
                        let current_lang = sh(&format!(
                            "{} ({})",
                            crate::i18n::language_meta(&self.t.locale).native,
                            self.t.locale
                        ));
                        egui::ComboBox::from_id_salt("scanx_lang")
                            .selected_text(current_lang)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for meta in LANGUAGES.iter() {
                                    let text = sh(&format!("{} ({})", meta.native, meta.code));
                                    if ui
                                        .selectable_label(self.t.locale == meta.code, text)
                                        .clicked()
                                    {
                                        chosen_lang = Some(meta.code.to_string());
                                    }
                                }
                            })
                            .response
                            .on_hover_text(lang_tip);
                        ui.label(RichText::new(lang_label).color(pal.muted));
                    });
                });
            });
        let changed = chosen_theme.is_some() || chosen_lang.is_some();
        if let Some(key) = chosen_theme {
            self.theme_key = key;
        }
        if let Some(code) = chosen_lang {
            self.pending_lang = Some(code);
        }
        // Save as soon as the user picks something (not on startup), so the
        // choice is already on disk even if the app is closed right after.
        if changed {
            self.save_settings();
        }
    }

    fn footer(&mut self, ctx: &Context, pal: &Theme) {
        let rtl = self.rtl();
        // Raw text here: sh_wrap shapes and wraps it line by line.
        let legal = self.t.tr("banner.legal");
        let frame = egui::Frame::none()
            .fill(pal.header)
            .inner_margin(egui::Margin::symmetric(16.0, 8.0))
            .stroke(Stroke::new(1.0_f32, pal.border));
        egui::TopBottomPanel::bottom("scanx_footer")
            .frame(frame)
            .show(ctx, |ui| {
                col(ui, rtl, |ui| {
                    sh_wrap(ui, &legal, 11.5, pal.muted, fill_width(ui));
                });
            });
    }

    fn reader_panel(&mut self, ctx: &Context, pal: &Theme) {
        let rtl = self.rtl();
        let heading = self.label("gui.reader_title");
        let frame = egui::Frame::none()
            .fill(pal.surface)
            .inner_margin(egui::Margin::same(12.0))
            .stroke(Stroke::new(1.0_f32, pal.border));
        egui::SidePanel::left("scanx_reader")
            .resizable(true)
            .default_width(600.0)
            .min_width(380.0)
            .max_width(980.0)
            .frame(frame)
            .show(ctx, |ui| {
                col(ui, rtl, |ui| {
                    ui.label(RichText::new(heading).size(16.0).strong().color(pal.text));
                    ui.add_space(2.0);
                    self.cbz_bar(ui, pal);
                    ui.add_space(4.0);
                    self.viewer(ui, ctx, pal);
                    ui.add_space(4.0);
                    self.reader_controls(ui, ctx, pal);
                });
            });
    }

    fn cbz_bar(&mut self, ui: &mut Ui, pal: &Theme) {
        let rtl = self.rtl();
        let label = self.label("gui.cbz_path_label");
        let open_label = self.label("gui.open_cbz");
        let cbz_tip = self.label("gui.open_cbz_title");
        row(ui, rtl, |ui| {
            ui.label(RichText::new(label).color(pal.muted));
            // `available_width` in a row is what is left after the label; keep
            // room for the Open button and the spacing before it.
            let button_width = 96.0;
            let spacing = ui.spacing().item_spacing.x;
            let available = ui.available_width();
            let field_width = if available.is_finite() {
                (available - button_width - spacing).max(80.0)
            } else {
                240.0
            };
            let field = egui::TextEdit::singleline(&mut self.form.cbz_path)
                .hint_text("downloads/chapter.cbz")
                .desired_width(field_width);
            ui.add(field);
            let mut open = false;
            ui.scope(|ui| {
                let w = &mut ui.visuals_mut().widgets;
                w.inactive.weak_bg_fill = pal.accent;
                w.inactive.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
                w.hovered.weak_bg_fill = pal.accent_hover;
                w.hovered.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
                open = ui
                    .add(
                        egui::Button::new(RichText::new(open_label).strong())
                            .min_size(egui::vec2(button_width, 28.0)),
                    )
                    .on_hover_text(cbz_tip)
                    .clicked();
            });
            if open {
                let path = PathBuf::from(self.form.cbz_path.trim());
                if path.as_os_str().is_empty() {
                    self.push_log("warning", self.t.tr("gui.reader_no_images"));
                } else {
                    self.pending_open = Some(path);
                }
            }
        });
    }

    fn viewer(&mut self, ui: &mut Ui, ctx: &Context, pal: &Theme) {
        let empty_text = self.label("gui.reader_empty");
        let tip = self.label("gui.reader_tip");
        let two = self.page_mode == 2;
        let wanted_height = ui.available_height() - 82.0;
        let height = if wanted_height.is_finite() {
            wanted_height.max(220.0)
        } else {
            360.0
        };
        let width = fill_width(ui);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, egui::Rounding::ZERO, pal.viewer);
        response.clone().on_hover_text(tip);

        if self.reader.is_empty() {
            let font = egui::FontId::proportional(14.0);
            let mut lines: Vec<String> = Vec::new();
            for line in empty_text.split('\n') {
                lines.push(line.to_string());
            }
            let line_height = 20.0;
            let start_y = rect.center().y - (lines.len() as f32 * line_height) / 2.0;
            for (index, line) in lines.iter().enumerate() {
                let pos = egui::pos2(
                    rect.center().x,
                    start_y + index as f32 * line_height + line_height / 2.0,
                );
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    line.as_str(),
                    font.clone(),
                    pal.viewer_fg,
                );
            }
            return;
        }

        let pages: Vec<usize> = if two && self.reader.index + 1 < self.reader.pages.len() {
            vec![self.reader.index, self.reader.index + 1]
        } else {
            vec![self.reader.index]
        };
        let count = pages.len() as f32;
        let gap = 6.0;
        let slot_width = (rect.width() - 16.0 - gap * (count - 1.0)) / count;
        let slot_height = rect.height() - 16.0;
        let mut textures: Vec<(usize, egui::TextureHandle)> = Vec::new();
        for page in &pages {
            if let Some(handle) = self.reader.texture(ctx, *page) {
                textures.push((*page, handle));
            }
        }
        for (slot, (_page, handle)) in textures.iter().enumerate() {
            let size = handle.size_vec2();
            if size.x <= 0.0 || size.y <= 0.0 {
                continue;
            }
            let scale = (slot_width / size.x).min(slot_height / size.y).max(0.01);
            let draw = size * scale;
            // Manga mode reads right to left: the first page is drawn on the right.
            let order = if self.manga {
                count - 1.0 - slot as f32
            } else {
                slot as f32
            };
            let center_x = rect.left() + 8.0 + slot_width / 2.0 + order * (slot_width + gap);
            let center = egui::pos2(center_x, rect.center().y);
            let image_rect = Rect::from_center_size(center, draw);
            painter.image(
                handle.id(),
                image_rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        if response.clicked() {
            let step = if two { 2 } else { 1 };
            let mut turn_next = false;
            let mut turn_prev = false;
            if let Some(pointer) = response.interact_pointer_pos() {
                let on_right = pointer.x >= rect.center().x;
                if self.manga {
                    if on_right {
                        turn_prev = true;
                    } else {
                        turn_next = true;
                    }
                } else if on_right {
                    turn_next = true;
                } else {
                    turn_prev = true;
                }
            }
            if turn_next {
                self.reader.next(step);
            } else if turn_prev {
                self.reader.previous(step);
            }
        }
    }

    fn reader_controls(&mut self, ui: &mut Ui, ctx: &Context, pal: &Theme) {
        let rtl = self.rtl();
        let prev_label = self.label("gui.prev_page");
        let next_label = self.label("gui.next_page");
        let mode_one = self.label("gui.page_mode_1");
        let mode_two = self.label("gui.page_mode_2");
        let reading_mode = self.label("gui.reading_mode");
        let reading_ltr = self.label("gui.reading_ltr");
        let reading_rtl = self.label("gui.reading_rtl");
        let total = self.reader.pages.len();
        let title = self.reader.title.clone();
        let index = self.reader.index;
        row(ui, rtl, |ui| {
            let step = if self.page_mode == 2 { 2 } else { 1 };
            if ui
                .add(egui::Button::new(prev_label).min_size(egui::vec2(44.0, 28.0)))
                .clicked()
            {
                self.reader.previous(step);
            }
            let counter = if total == 0 {
                "- / -".to_string()
            } else if self.page_mode == 2 && index + 1 < total {
                format!("{}-{} / {}", index + 1, index + 2, total)
            } else {
                format!("{} / {}", index + 1, total)
            };
            ui.label(RichText::new(counter).strong().color(pal.text));
            if ui
                .add(egui::Button::new(next_label).min_size(egui::vec2(44.0, 28.0)))
                .clicked()
            {
                self.reader.next(step);
            }
            widgets::radio_value(ui, rtl, &mut self.page_mode, 1u8, mode_one, pal.text);
            widgets::radio_value(ui, rtl, &mut self.page_mode, 2u8, mode_two, pal.text);
        });
        // Reading direction: LTR for comics, graphic novels and BD; RTL for manga.
        row(ui, rtl, |ui| {
            ui.label(RichText::new(reading_mode).color(pal.muted));
            widgets::radio_value(ui, rtl, &mut self.manga, false, reading_ltr, pal.text);
            widgets::radio_value(ui, rtl, &mut self.manga, true, reading_rtl, pal.text);
        });
        if !title.is_empty() {
            ui.label(RichText::new(sh(&title)).size(11.5).color(pal.muted));
        }
        let _ = ctx;
    }

    fn controls_panel(&mut self, ctx: &Context, pal: &Theme) {
        let rtl = self.rtl();
        let frame = egui::Frame::none()
            .fill(pal.bg)
            .inner_margin(egui::Margin::same(12.0));
        let mut action = form::FormAction::default();
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("scanx_form_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    action = self.form_ui(ui, pal, rtl);
                });
        });
        if action.start {
            self.start(ctx);
        }
        if action.pause {
            self.toggle_pause();
        }
        if action.cancel {
            self.cancel();
        }
    }

    fn log_panel(&mut self, ctx: &Context, pal: &Theme) {
        let rtl = self.rtl();
        let heading = self.label("gui.log_title");
        let clear_label = self.label("gui.log_clear");
        let frame = egui::Frame::none()
            .fill(pal.surface)
            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
            .stroke(Stroke::new(1.0_f32, pal.border));
        egui::TopBottomPanel::bottom("scanx_log")
            .resizable(true)
            .default_height(150.0)
            .min_height(80.0)
            .max_height(360.0)
            .frame(frame)
            .show(ctx, |ui| {
                row(ui, rtl, |ui| {
                    ui.label(RichText::new(heading).strong().color(pal.text));
                    let inner = if rtl {
                        Layout::left_to_right(Align::Center)
                    } else {
                        Layout::right_to_left(Align::Center)
                    };
                    ui.with_layout(inner, |ui| {
                        if ui.small_button(clear_label).clicked() {
                            self.logs.clear();
                        }
                    });
                });
                ui.add_space(2.0);
                let bg = pal.log_bg;
                egui::Frame::none()
                    .fill(bg)
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("scanx_log_scroll")
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.set_min_width(fill_width(ui));
                                for (level, message) in &self.logs {
                                    let color = match level.as_str() {
                                        "success" => pal.success,
                                        "warning" => pal.warning,
                                        "error" => pal.error,
                                        _ => pal.info,
                                    };
                                    col(ui, rtl, |ui| {
                                        sh_wrap(ui, message, 12.5, color, fill_width(ui));
                                    });
                                }
                            });
                    });
            });
    }

    fn picker_window(&mut self, ctx: &Context, pal: &Theme) {
        let Some(picker) = &self.picker else {
            return;
        };
        let rtl = self.rtl();
        let title = self.label("gui.browse_title");
        let up_label = self.label("gui.picker_up");
        let empty_label = self.label("gui.picker_empty");
        let choose_label = self.label("gui.picker_choose");
        let cancel_label = self.label("common.cancel");
        let current = picker.current.to_string_lossy().to_string();
        let entries: Vec<PathBuf> = picker.entries.clone();
        let error = picker.error.clone();
        let mut action: Option<PickerAction> = None;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(pal.surface))
            .show(ctx, |ui| {
                col(ui, rtl, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(sh(&current)).strong().color(pal.text))
                            .truncate(),
                    );
                    if let Some(error) = &error {
                        ui.label(RichText::new(sh(error)).size(12.0).color(pal.error));
                    }
                    let mut go_up = false;
                    row(ui, rtl, |ui| {
                        if ui.button(up_label.clone()).clicked() {
                            go_up = true;
                        }
                    });
                    if go_up {
                        action = Some(PickerAction::Up);
                    }
                    egui::Frame::none()
                        .fill(pal.surface_alt)
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("scanx_picker_scroll")
                                .max_height(240.0)
                                .min_scrolled_height(240.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_min_width(fill_width(ui));
                                    if entries.is_empty() && error.is_none() {
                                        ui.label(
                                            RichText::new(empty_label.clone()).color(pal.muted),
                                        );
                                    }
                                    for entry in &entries {
                                        let name = entry
                                            .file_name()
                                            .map(|value| value.to_string_lossy().to_string())
                                            .unwrap_or_default();
                                        let text = format!("▸ {}", sh(&name));
                                        if ui.selectable_label(false, text).clicked() {
                                            action = Some(PickerAction::Enter(entry.clone()));
                                        }
                                    }
                                });
                        });
                    ui.add_space(4.0);
                    let mut choose = false;
                    let mut cancel = false;
                    row(ui, rtl, |ui| {
                        if ui.button(cancel_label.clone()).clicked() {
                            cancel = true;
                        }
                        ui.scope(|ui| {
                            let w = &mut ui.visuals_mut().widgets;
                            w.inactive.weak_bg_fill = pal.accent;
                            w.inactive.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
                            w.hovered.weak_bg_fill = pal.accent_hover;
                            w.hovered.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
                            if ui
                                .button(RichText::new(choose_label.clone()).strong())
                                .clicked()
                            {
                                choose = true;
                            }
                        });
                    });
                    if choose {
                        action = Some(PickerAction::Choose);
                    } else if cancel {
                        action = Some(PickerAction::Cancel);
                    }
                });
            });
        match action {
            Some(PickerAction::Up) => {
                let parent = self
                    .picker
                    .as_ref()
                    .and_then(|picker| picker.current.parent().map(|path| path.to_path_buf()));
                if let (Some(parent), Some(picker)) = (parent, self.picker.as_mut()) {
                    picker.go_to(parent);
                }
            }
            Some(PickerAction::Enter(path)) => {
                if let Some(picker) = self.picker.as_mut() {
                    picker.go_to(path);
                }
            }
            Some(PickerAction::Choose) => {
                if let Some(picker) = self.picker.take() {
                    self.form.out = picker.current.to_string_lossy().to_string();
                }
            }
            Some(PickerAction::Cancel) => {
                self.picker = None;
            }
            None => {}
        }
    }

    fn exit_confirm(&mut self, ctx: &Context, pal: &Theme) {
        if !self.show_exit_confirm {
            return;
        }
        let rtl = self.rtl();
        let title = self.label("gui.confirm_exit_title");
        let question = self.label("gui.confirm_exit");
        let yes_label = self.label("common.yes");
        let no_label = self.label("common.no");
        let mut quit = false;
        let mut stay = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(pal.surface))
            .show(ctx, |ui| {
                col(ui, rtl, |ui| {
                    ui.label(RichText::new(question).color(pal.text));
                    row(ui, rtl, |ui| {
                        if ui.button(no_label.clone()).clicked() {
                            stay = true;
                        }
                        if ui
                            .button(RichText::new(yes_label.clone()).strong())
                            .clicked()
                        {
                            quit = true;
                        }
                    });
                });
            });
        if stay {
            self.show_exit_confirm = false;
        }
        if quit {
            self.allow_close = true;
            self.show_exit_confirm = false;
            if let Some(control) = &self.control {
                control.cancel();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// "Update available" window: version, release notes and a link.
    /// Nothing is downloaded or replaced automatically.
    fn update_window(&mut self, ctx: &Context, pal: &Theme) {
        if !self.show_update {
            return;
        }
        let Some(release) = self.update.clone() else {
            return;
        };
        let rtl = self.rtl();
        let title = self.label("update.available_title");
        let text = self.label_with(
            "update.available_text",
            &[
                ("version", release.version.clone()),
                ("current", env!("CARGO_PKG_VERSION").to_string()),
            ],
        );
        let notes_heading = self.label("update.notes");
        let no_notes = self.label("update.no_notes");
        let open_label = self.label("update.open_release");
        let later_label = self.label("update.later");
        let mut open = false;
        let mut close = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(egui::Frame::window(&ctx.style()).fill(pal.surface))
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                col(ui, rtl, |ui| {
                    sh_wrap(ui, &text, 14.0, pal.text, 420.0);
                    ui.add_space(6.0);
                    ui.label(RichText::new(notes_heading).strong().color(pal.text));
                    egui::ScrollArea::vertical()
                        .id_salt("scanx_update_notes")
                        .max_height(220.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if release.notes.trim().is_empty() {
                                ui.label(
                                    RichText::new(no_notes.clone()).size(13.0).color(pal.muted),
                                );
                            } else {
                                // Shown as plain text: no Markdown renderer in egui.
                                sh_wrap(ui, &release.notes, 13.0, pal.muted, 420.0);
                            }
                        });
                    ui.add_space(8.0);
                    row(ui, rtl, |ui| {
                        if ui.button(later_label.clone()).clicked() {
                            close = true;
                        }
                        if ui
                            .button(RichText::new(open_label.clone()).strong())
                            .clicked()
                        {
                            open = true;
                        }
                    });
                });
            });
        if open {
            // Only the release page is opened; the browser handles the rest.
            let _ = update::open_url(&release.url);
            close = true;
        }
        if close {
            self.show_update = false;
            self.update = None;
        }
    }

    fn drop_overlay(&self, ctx: &Context, pal: &Theme) {
        let hovering = ctx.input(|input| !input.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let text = self.label("gui.open_cbz_title");
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("scanx_drop"),
        ));
        let screen = ctx.screen_rect();
        painter.rect_filled(
            screen,
            egui::Rounding::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        );
        painter.text(
            screen.center(),
            Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(22.0),
            pal.accent_fg,
        );
    }
}

enum PickerAction {
    Up,
    Enter(PathBuf),
    Choose,
    Cancel,
}

impl eframe::App for ScanxApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.ui(ctx);
    }
}

impl ScanxApp {
    /// Lay out and draw one frame. Kept free of eframe types so the same code
    /// can run in a headless egui context (see the tests at the bottom).
    pub(crate) fn ui(&mut self, ctx: &Context) {
        if let Some(code) = self.pending_lang.take() {
            self.set_language(ctx, &code);
        }
        if self.applied_theme != Some(self.theme_key) {
            self.apply_theme(ctx);
        }
        self.handle_dropped_files(ctx);
        if let Some(path) = self.pending_open.take() {
            self.open_cbz_path(path);
        }
        self.poll_events(ctx);
        self.poll_update();

        // Ask before closing the window while a download is running.
        if ctx.input(|input| input.viewport().close_requested()) {
            if self.running && !self.allow_close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.show_exit_confirm = true;
            }
        }

        let palette = theme(self.theme_key);
        self.top_panel(ctx, &palette);
        self.footer(ctx, &palette);
        self.log_panel(ctx, &palette);
        self.reader_panel(ctx, &palette);
        self.controls_panel(ctx, &palette);
        self.picker_window(ctx, &palette);
        self.exit_confirm(ctx, &palette);
        self.update_window(ctx, &palette);
        self.drop_overlay(ctx, &palette);
    }
}

/// Window and taskbar icon, decoded from the PNG embedded at compile time.
pub(crate) fn window_icon() -> Option<std::sync::Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/brand/scanx-icon.png");
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(std::sync::Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

/// Open the ScanX window. Returns the process exit code.
pub fn launch(locale: Option<String>) -> i32 {
    // Load the saved language and theme before the window is built; an explicit
    // locale argument still wins for this session.
    let saved = Settings::load();
    let code = locale
        .or(saved.language)
        .unwrap_or_else(crate::i18n::detect_locale);
    let theme_key = saved.theme;
    let t = Translator::new(&code);
    // Plain logical Unicode: the OS draws and shapes its own title bar.
    let title = t.tr("gui.window_title");
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(title.clone())
        .with_inner_size([1220.0, 820.0])
        .with_min_inner_size([980.0, 660.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let start_locale = t.locale.clone();
    let result = eframe::run_native(
        &title,
        options,
        Box::new(move |cc| Ok(Box::new(ScanxApp::new(cc, &start_locale, theme_key)))),
    );
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!(
                "{} {}",
                t.tr("cli.error_prefix"),
                t.trf("cli.gui_unavailable", &[("error", error.to_string())])
            );
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    fn frame_input(time: f64, pointer: Option<egui::Pos2>) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1220.0, 820.0),
            )),
            time: Some(time),
            predicted_dt: 1.0 / 60.0,
            focused: true,
            events: pointer
                .map(|pos| vec![egui::Event::PointerMoved(pos)])
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    #[test]
    fn window_icon_is_embedded() {
        let icon = window_icon().expect("assets/brand/scanx-icon.png must decode");
        assert_eq!(icon.width, 512);
        assert_eq!(icon.height, 512);
        assert_eq!(icon.rgba.len(), 512 * 512 * 4);
        // The rounded corners are transparent, the centre is opaque.
        assert_eq!(icon.rgba[3], 0);
        let centre = ((256 * 512) + 256) * 4 + 3;
        assert_eq!(icon.rgba[centre], 255);
    }

    /// egui 0.29 panics in `hit_test_on_close` when the pointer is over a widget
    /// whose full rectangle contains NaN (upstream issue #6756, only fixed by
    /// PR #8479 in a later release). Drive the real panels headlessly with the
    /// pointer over every region of the window and make sure nothing panics.
    #[test]
    fn pointer_over_ui_never_panics() {
        for locale in ["en", "ar", "ja"] {
            for tab in [Tab::Download, Tab::Advanced] {
                let ctx = Context::default();
                let mut app = ScanxApp::with_locale(locale);
                app.tab = tab;
                app.apply_theme(&ctx);
                let mut time = 0.0;
                for _ in 0..2 {
                    let _ = ctx.run(frame_input(time, None), |ctx| app.ui(ctx));
                    time += 1.0 / 60.0;
                }
                let mut y = 4.0;
                while y < 820.0 {
                    let mut x = 4.0;
                    while x < 1220.0 {
                        let _ =
                            ctx.run(frame_input(time, Some(egui::pos2(x, y))), |ctx| app.ui(ctx));
                        time += 1.0 / 60.0;
                        x += 28.0;
                    }
                    y += 22.0;
                }
            }
        }
    }
}

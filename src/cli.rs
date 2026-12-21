//! Command line interface for ScanX.
//!
//! The argument parser is hand-written (no `clap`) so that usage, help, groups,
//! errors, the banner, logs and the progress bar all come from the same
//! embedded locale catalogs as the desktop window.

use std::collections::{HashMap, HashSet};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::core::{
    download_chapter_with_control, is_valid_url, parse_eink, parse_pages, safe_name, slug_for,
    Control, DownloadOptions, Events, ScanError,
};
use crate::i18n::{resolve_locale, Translator, LANGUAGES};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// --------------------------------------------------------------- CLI table
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Positional,
    Options,
    Download,
    Image,
    Network,
    General,
}

const GROUPS: [(Group, &str); 6] = [
    (Group::Positional, "cli.group_positionals"),
    (Group::Options, "cli.group_options"),
    (Group::Download, "cli.group_download"),
    (Group::Image, "cli.group_image"),
    (Group::Network, "cli.group_network"),
    (Group::General, "cli.group_general"),
];

struct Spec {
    long: &'static str,
    short: Option<char>,
    /// Placeholder shown after the option name; `None` for boolean flags.
    value: Option<&'static str>,
    help: &'static str,
    group: Group,
}

const SPECS: &[Spec] = &[
    Spec {
        long: "file",
        short: None,
        value: Some("FILE"),
        help: "cli.file_help",
        group: Group::Options,
    },
    Spec {
        long: "pattern",
        short: None,
        value: Some("TEMPLATE"),
        help: "cli.pattern_help",
        group: Group::Options,
    },
    Spec {
        long: "start",
        short: None,
        value: Some("N"),
        help: "cli.start_help",
        group: Group::Options,
    },
    Spec {
        long: "end",
        short: None,
        value: Some("N"),
        help: "cli.end_help",
        group: Group::Options,
    },
    Spec {
        long: "cbz",
        short: None,
        value: None,
        help: "cli.cbz_help",
        group: Group::Download,
    },
    Spec {
        long: "pdf",
        short: None,
        value: None,
        help: "cli.pdf_help",
        group: Group::Download,
    },
    Spec {
        long: "clean",
        short: None,
        value: None,
        help: "cli.clean_help",
        group: Group::Download,
    },
    Spec {
        long: "name",
        short: None,
        value: Some("NAME"),
        help: "cli.name_help",
        group: Group::Download,
    },
    Spec {
        long: "skip",
        short: None,
        value: Some("PAGES"),
        help: "cli.skip_help",
        group: Group::Download,
    },
    Spec {
        long: "page-from",
        short: None,
        value: Some("N"),
        help: "cli.page_from_help",
        group: Group::Download,
    },
    Spec {
        long: "page-to",
        short: None,
        value: Some("N"),
        help: "cli.page_to_help",
        group: Group::Download,
    },
    Spec {
        long: "render",
        short: None,
        value: None,
        help: "cli.render_help",
        group: Group::Download,
    },
    Spec {
        long: "selector",
        short: None,
        value: Some("CSS"),
        help: "cli.selector_help",
        group: Group::Download,
    },
    Spec {
        long: "force",
        short: None,
        value: None,
        help: "cli.force_help",
        group: Group::Download,
    },
    Spec {
        long: "allow-partial",
        short: None,
        value: None,
        help: "cli.allow_partial_help",
        group: Group::Download,
    },
    Spec {
        long: "rotate",
        short: None,
        value: Some("ANGLE"),
        help: "cli.rotate_help",
        group: Group::Image,
    },
    Spec {
        long: "rotate-pages",
        short: None,
        value: Some("PAGES"),
        help: "cli.rotate_pages_help",
        group: Group::Image,
    },
    Spec {
        long: "eink",
        short: None,
        value: Some("PROFILE"),
        help: "cli.eink_help",
        group: Group::Image,
    },
    Spec {
        long: "out",
        short: None,
        value: Some("DIR"),
        help: "cli.out_help",
        group: Group::Network,
    },
    Spec {
        long: "workers",
        short: None,
        value: Some("N"),
        help: "cli.workers_help",
        group: Group::Network,
    },
    Spec {
        long: "retries",
        short: None,
        value: Some("N"),
        help: "cli.retries_help",
        group: Group::Network,
    },
    Spec {
        long: "rate",
        short: None,
        value: Some("N"),
        help: "cli.rate_help",
        group: Group::Network,
    },
    Spec {
        long: "delay",
        short: None,
        value: Some("SECONDS"),
        help: "cli.delay_help",
        group: Group::Network,
    },
    Spec {
        long: "lang",
        short: None,
        value: Some("CODE"),
        help: "cli.lang_help",
        group: Group::General,
    },
    Spec {
        long: "gui",
        short: None,
        value: None,
        help: "cli.gui_help",
        group: Group::General,
    },
    Spec {
        long: "list-languages",
        short: None,
        value: None,
        help: "cli.list_languages_help",
        group: Group::General,
    },
    Spec {
        long: "check-locales",
        short: None,
        value: None,
        help: "cli.check_locales_help",
        group: Group::General,
    },
    Spec {
        long: "help",
        short: Some('h'),
        value: None,
        help: "cli.help_help",
        group: Group::General,
    },
    Spec {
        long: "version",
        short: Some('V'),
        value: None,
        help: "cli.version_help",
        group: Group::General,
    },
];

fn spec_by_long(name: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.long == name)
}

fn spec_by_short(letter: char) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.short == Some(letter))
}

fn option_label(spec: &Spec) -> String {
    let mut label = String::new();
    if let Some(short) = spec.short {
        label.push_str(&format!("-{}, ", short));
    }
    label.push_str("--");
    label.push_str(spec.long);
    if let Some(value) = spec.value {
        label.push(' ');
        label.push_str(value);
    }
    label
}

struct Parsed {
    flags: HashSet<String>,
    values: HashMap<String, Vec<String>>,
    positionals: Vec<String>,
}

impl Parsed {
    fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.values
            .get(name)
            .and_then(|list| list.last())
            .map(|text| text.as_str())
    }
}

// ------------------------------------------------------------- text widths
fn char_width(ch: char) -> usize {
    let code = ch as u32;
    if code < 0x20 || (0x7F..0xA0).contains(&code) {
        return 0;
    }
    if code < 0x300 {
        return 1;
    }
    if (0x300..=0x36F).contains(&code)
        || (0x200B..=0x200F).contains(&code)
        || (0x202A..=0x202E).contains(&code)
        || (0xFE00..=0xFE0F).contains(&code)
    {
        return 0;
    }
    if (0x1100..=0x115F).contains(&code)
        || (0x2E80..=0x303E).contains(&code)
        || (0x3041..=0x33FF).contains(&code)
        || (0x3400..=0x4DBF).contains(&code)
        || (0x4E00..=0x9FFF).contains(&code)
        || (0xA000..=0xA4CF).contains(&code)
        || (0xAC00..=0xD7A3).contains(&code)
        || (0xF900..=0xFAFF).contains(&code)
        || (0xFE30..=0xFE4F).contains(&code)
        || (0xFF00..=0xFF60).contains(&code)
        || (0xFFE0..=0xFFE6).contains(&code)
        || (0x20000..=0x2FFFD).contains(&code)
        || (0x30000..=0x3FFFD).contains(&code)
    {
        return 2;
    }
    1
}

fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

/// Break text into lines no wider than `width` terminal cells.
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        let mut line_width = 0usize;
        for word in paragraph.split(' ') {
            let word_width = display_width(word);
            let gap = if line.is_empty() { 0 } else { 1 };
            if line_width + gap + word_width <= width {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
                line_width += gap + word_width;
            } else if word_width > width {
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    line_width = 0;
                }
                for ch in word.chars() {
                    let cell = char_width(ch);
                    if line_width + cell > width && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        line_width = 0;
                    }
                    line.push(ch);
                    line_width += cell;
                }
            } else {
                lines.push(std::mem::take(&mut line));
                line.push_str(word);
                line_width = word_width;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

// ------------------------------------------------------------------ colors
#[derive(Clone, Copy)]
struct Style {
    color: bool,
}

impl Style {
    fn detect() -> Self {
        let no_color = std::env::var_os("NO_COLOR")
            .map(|value| !value.is_empty())
            .unwrap_or(false);
        let dumb = std::env::var("TERM")
            .map(|value| value == "dumb")
            .unwrap_or(false);
        let tty = std::io::stdout().is_terminal();
        Style {
            color: tty && !no_color && !dumb,
        }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{}m{}\x1b[0m", code, text)
        } else {
            text.to_string()
        }
    }

    fn level_code(&self, level: &str) -> &'static str {
        match level {
            "success" => "32",
            "warning" => "33",
            "error" => "31",
            _ => "36",
        }
    }

    fn level_icon(&self, level: &str) -> &'static str {
        match level {
            "success" => "✓",
            "warning" => "!",
            "error" => "✗",
            _ => "›",
        }
    }
}

// ------------------------------------------------------------------ banner
fn box_row(text: &str, inner: usize) -> String {
    let pad = inner.saturating_sub(1 + display_width(text));
    format!("│ {}{} │", text, " ".repeat(pad))
}

fn banner_lines(t: &Translator, style: &Style, inner: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let top = style.paint("2", &format!("╭{}╮", "─".repeat(inner)));
    let middle = style.paint("2", &format!("├{}┤", "─".repeat(inner)));
    let bottom = style.paint("2", &format!("╰{}╯", "─".repeat(inner)));
    lines.push(top);
    let title = format!("{}  ·  {}", t.tr("app.name"), t.tr("app.tagline"));
    for line in wrap_text(&title, inner.saturating_sub(2)) {
        lines.push(style.paint("1", &box_row(&line, inner)));
    }
    let version = t.trf("app.version", &[("version", VERSION.to_string())]);
    lines.push(box_row(&version, inner));
    lines.push(middle.clone());
    for line in wrap_text(&t.tr("banner.legal"), inner.saturating_sub(2)) {
        lines.push(box_row(&line, inner));
    }
    lines.push(bottom);
    lines
}

fn print_banner(t: &Translator, style: &Style) {
    let mut out = std::io::stdout();
    for line in banner_lines(t, style, 68) {
        let _ = writeln!(out, "{}", line);
    }
    let _ = writeln!(out);
}

// --------------------------------------------------------------- help text
fn print_help(t: &Translator, style: &Style) {
    let mut out = std::io::stdout();
    let mut lines: Vec<String> = Vec::new();
    lines.push(style.paint(
        "1",
        &format!("{}  ·  {}", t.tr("app.name"), t.tr("app.tagline")),
    ));
    lines.push(t.trf("app.version", &[("version", VERSION.to_string())]));
    for line in wrap_text(&t.tr("cli.description"), 78) {
        lines.push(line);
    }
    lines.push(String::new());

    lines.push(style.paint("1", &format!("{}:", t.tr("cli.usage_label"))));
    let usages = [
        "scanx [options] URL [URL ...]",
        "scanx --file FILE [options]",
        "scanx --pattern TEMPLATE --start N --end N [options]",
        "scanx --gui [options]",
        "scanx --list-languages",
    ];
    for usage in usages {
        lines.push(format!("  {}", style.paint("36", usage)));
    }

    let positional_help = t.tr("cli.urls_help");
    let label_width = SPECS
        .iter()
        .map(|spec| display_width(&option_label(spec)))
        .max()
        .unwrap_or(0)
        .max(display_width("URL ..."));
    for (group, heading_key) in GROUPS {
        lines.push(String::new());
        lines.push(style.paint("1", &format!("{}:", t.tr(heading_key))));
        if group == Group::Positional {
            let label = "URL ...";
            let pad = label_width.saturating_sub(display_width(label)) + 2;
            lines.push(format!(
                "  {}{}{}",
                style.paint("36", label),
                " ".repeat(pad),
                positional_help
            ));
        }
        for spec in SPECS.iter().filter(|spec| spec.group == group) {
            let label = option_label(spec);
            let pad = label_width.saturating_sub(display_width(&label)) + 2;
            let help = t.tr(spec.help);
            let mut help_lines =
                wrap_text(&help, 78usize.saturating_sub(4 + label_width + 2).max(24)).into_iter();
            let first = help_lines.next().unwrap_or_default();
            lines.push(format!(
                "  {}{}{}",
                style.paint("36", &label),
                " ".repeat(pad),
                first
            ));
            for extra in help_lines {
                lines.push(format!(
                    "  {}{}{}",
                    " ".repeat(label_width),
                    " ".repeat(2),
                    extra
                ));
            }
        }
    }

    let epilog = t.tr("cli.epilog");
    lines.push(String::new());
    for line in epilog.split('\n') {
        if line.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        for piece in wrap_text(line.trim(), 78) {
            lines.push(piece);
        }
    }
    for line in lines {
        let _ = writeln!(out, "{}", line);
    }
}

fn print_version(t: &Translator) {
    println!("{} {}", t.tr("app.name"), VERSION);
}

fn print_languages(t: &Translator, style: &Style) {
    println!("{}", style.paint("1", &t.tr("cli.list_languages_title")));
    let code_w = display_width(&t.tr("cli.col_code")).max(4);
    let native_w = LANGUAGES
        .iter()
        .map(|meta| display_width(meta.native))
        .max()
        .unwrap_or(8)
        .max(display_width(&t.tr("cli.col_language")));
    let english_w = LANGUAGES
        .iter()
        .map(|meta| display_width(meta.english))
        .max()
        .unwrap_or(8)
        .max(display_width(&t.tr("cli.col_english")));
    let pad = |text: &str, width: usize| {
        format!(
            "{}{}",
            text,
            " ".repeat(width.saturating_sub(display_width(text)))
        )
    };
    let header = format!(
        "  {}  {}  {}  {}",
        pad(&t.tr("cli.col_code"), code_w),
        pad(&t.tr("cli.col_language"), native_w),
        pad(&t.tr("cli.col_english"), english_w),
        t.tr("cli.col_direction")
    );
    println!("{}", style.paint("2", &header));
    for meta in LANGUAGES.iter() {
        let direction = if meta.rtl {
            t.tr("cli.dir_rtl")
        } else {
            t.tr("cli.dir_ltr")
        };
        let mut code = pad(meta.code, code_w);
        if meta.code == t.locale {
            code.push_str(&format!(" ({})", t.tr("cli.current_marker")));
        }
        println!(
            "  {}  {}  {}  {}",
            code,
            pad(meta.native, native_w),
            pad(meta.english, english_w),
            direction
        );
    }
}

// ------------------------------------------------------------------ parsing
fn scan_lang(args: &[String]) -> Option<String> {
    let mut found: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--" {
            break;
        }
        if arg == "--lang" {
            if let Some(value) = args.get(index + 1) {
                found = Some(value.clone());
            }
            index += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--lang=") {
            found = Some(value.to_string());
        }
        index += 1;
    }
    found
}

fn parse_args(args: &[String], t: &Translator) -> Result<Parsed, ScanError> {
    let mut parsed = Parsed {
        flags: HashSet::new(),
        values: HashMap::new(),
        positionals: Vec::new(),
    };
    let mut index = 0usize;
    let mut only_positionals = false;
    while index < args.len() {
        let arg = args[index].clone();
        index += 1;
        if only_positionals {
            parsed.positionals.push(arg);
            continue;
        }
        if arg == "--" {
            only_positionals = true;
            continue;
        }
        if let Some(body) = arg.strip_prefix("--") {
            let (name, inline) = match body.split_once('=') {
                Some((left, right)) => (left.to_string(), Some(right.to_string())),
                None => (body.to_string(), None),
            };
            let Some(spec) = spec_by_long(&name) else {
                return Err(ScanError::with(
                    "cli.error_unknown_option",
                    vec![("option", format!("--{}", name))],
                ));
            };
            if spec.value.is_some() {
                let value = match inline {
                    Some(value) => value,
                    None => {
                        if index < args.len() {
                            let value = args[index].clone();
                            index += 1;
                            value
                        } else {
                            return Err(ScanError::with(
                                "cli.error_missing_value",
                                vec![("option", format!("--{}", spec.long))],
                            ));
                        }
                    }
                };
                parsed
                    .values
                    .entry(spec.long.to_string())
                    .or_default()
                    .push(value);
            } else {
                if inline.is_some() {
                    return Err(ScanError::with(
                        "cli.error_unknown_option",
                        vec![("option", format!("--{}", arg.trim_start_matches("--")))],
                    ));
                }
                parsed.flags.insert(spec.long.to_string());
            }
        } else if arg.len() > 1 && arg.starts_with('-') {
            let mut letters = arg[1..].chars();
            let first = letters.next().unwrap_or(' ');
            if letters.next().is_some() {
                return Err(ScanError::with(
                    "cli.error_unknown_option",
                    vec![("option", arg.clone())],
                ));
            }
            match spec_by_short(first) {
                Some(spec) => {
                    parsed.flags.insert(spec.long.to_string());
                }
                None => {
                    let _ = t;
                    return Err(ScanError::with(
                        "cli.error_unknown_option",
                        vec![("option", arg.clone())],
                    ));
                }
            }
        } else {
            parsed.positionals.push(arg);
        }
    }
    Ok(parsed)
}

fn parse_i64(parsed: &Parsed, name: &str) -> Result<Option<i64>, ScanError> {
    match parsed.value(name) {
        None => Ok(None),
        Some(raw) => raw.trim().parse::<i64>().map(Some).map_err(|_| {
            ScanError::with(
                "cli.error_not_number",
                vec![
                    ("option", format!("--{}", name)),
                    ("value", raw.to_string()),
                ],
            )
        }),
    }
}

fn parse_f64(parsed: &Parsed, name: &str) -> Result<Option<f64>, ScanError> {
    match parsed.value(name) {
        None => Ok(None),
        Some(raw) => match raw.trim().parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(Some(value)),
            _ => Err(ScanError::with(
                "cli.error_not_number",
                vec![
                    ("option", format!("--{}", name)),
                    ("value", raw.to_string()),
                ],
            )),
        },
    }
}

/// Expand `{n}` and `{n:02d}` in a URL template.
pub fn format_pattern(template: &str, number: i64) -> Result<String, String> {
    let mut out = String::with_capacity(template.len() + 8);
    let mut rest = template;
    while let Some(offset) = rest.find(|ch| ch == '{' || ch == '}') {
        out.push_str(&rest[..offset]);
        let after = &rest[offset..];
        if after.starts_with('}') {
            return Err(format!(
                "unbalanced '}}' at character {}",
                offset + (template.len() - rest.len())
            ));
        }
        let Some(end) = after.find('}') else {
            return Err(format!(
                "unbalanced '{{' at character {}",
                offset + (template.len() - rest.len())
            ));
        };
        let token = &after[1..end];
        let Some(spec) = token.strip_prefix('n') else {
            return Err(format!(
                "unknown token {{{}}} (only {{n}} is supported)",
                token
            ));
        };
        let formatted = if spec.is_empty() {
            number.to_string()
        } else if let Some(format) = spec.strip_prefix(':') {
            let digits = format.strip_suffix('d').unwrap_or(format);
            if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
                return Err(format!(
                    "unsupported format {{{}}} (example: {{n:02d}})",
                    token
                ));
            }
            let width: usize = digits.parse().unwrap_or(1).min(12);
            format!("{:0width$}", number, width = width)
        } else {
            return Err(format!(
                "unknown token {{{}}} (only {{n}} is supported)",
                token
            ));
        };
        out.push_str(&formatted);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Every option, validated and ready to run.
pub struct CliOptions {
    pub urls: Vec<String>,
    pub out: PathBuf,
    pub render: bool,
    pub selector: Option<String>,
    pub formats: Vec<String>,
    pub clean: bool,
    pub name: Option<String>,
    pub skip: HashSet<usize>,
    pub page_from: usize,
    pub page_to: usize,
    pub rotate: u32,
    pub rotate_pages: HashSet<usize>,
    pub workers: usize,
    pub retries: usize,
    pub rate: f64,
    pub delay: f64,
    pub eink: Option<(u32, u32)>,
    pub force: bool,
    pub allow_partial: bool,
}

fn build_options(parsed: &Parsed, t: &Translator) -> Result<CliOptions, ScanError> {
    let workers = parse_i64(parsed, "workers")?.unwrap_or(6);
    if workers < 1 {
        return Err(ScanError::new("cli.error_workers"));
    }
    let retries = parse_i64(parsed, "retries")?.unwrap_or(4);
    if retries < 1 {
        return Err(ScanError::new("cli.error_retries"));
    }
    let delay = parse_f64(parsed, "delay")?.unwrap_or(1.0);
    if delay < 0.0 {
        return Err(ScanError::new("cli.error_delay"));
    }
    let rate = parse_f64(parsed, "rate")?.unwrap_or(4.0);
    if rate < 0.0 {
        return Err(ScanError::new("cli.error_rate"));
    }
    let page_from = parse_i64(parsed, "page-from")?.unwrap_or(1);
    if page_from < 1 {
        return Err(ScanError::new("cli.error_page_from"));
    }
    let page_to = parse_i64(parsed, "page-to")?.unwrap_or(0);
    if page_to < 0 {
        return Err(ScanError::new("cli.error_page_to"));
    }
    if page_to != 0 && page_to < page_from {
        return Err(ScanError::new("cli.error_page_range"));
    }
    let rotate = parse_i64(parsed, "rotate")?.unwrap_or(0);
    if !matches!(rotate, 0 | 90 | 180 | 270) {
        return Err(ScanError::new("cli.error_rotate"));
    }

    let mut urls: Vec<String> = Vec::new();
    for url in &parsed.positionals {
        let trimmed = url.trim();
        if !is_valid_url(trimmed) {
            return Err(ScanError::with(
                "cli.error_invalid_url",
                vec![("url", url.clone())],
            ));
        }
        urls.push(trimmed.to_string());
    }

    if let Some(path) = parsed.value("file") {
        let text = std::fs::read_to_string(path).map_err(|error| {
            ScanError::with(
                "cli.error_file_read",
                vec![("path", path.to_string()), ("error", error.to_string())],
            )
        })?;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if !is_valid_url(line) {
                return Err(ScanError::with(
                    "cli.error_invalid_url",
                    vec![("url", line.to_string())],
                ));
            }
            urls.push(line.to_string());
        }
    }

    if let Some(pattern) = parsed.value("pattern") {
        let start = parse_i64(parsed, "start")?;
        let end = parse_i64(parsed, "end")?;
        let (Some(start), Some(end)) = (start, end) else {
            return Err(ScanError::new("cli.error_pattern_range"));
        };
        if start < 1 {
            return Err(ScanError::new("cli.error_start"));
        }
        if end < 1 {
            return Err(ScanError::new("cli.error_end"));
        }
        if start > end {
            return Err(ScanError::new("cli.error_pattern_order"));
        }
        if !pattern.contains("{n") {
            return Err(ScanError::new("cli.error_pattern_placeholder"));
        }
        for number in start..=end {
            let url = format_pattern(pattern, number).map_err(|error| {
                ScanError::with("cli.error_pattern_format", vec![("error", error)])
            })?;
            if !is_valid_url(&url) {
                return Err(ScanError::with("cli.error_invalid_url", vec![("url", url)]));
            }
            urls.push(url);
        }
    }

    if urls.is_empty() {
        return Err(ScanError::new("cli.error_no_urls"));
    }

    let skip = match parsed.value("skip") {
        Some(text) => parse_pages(text)?,
        None => HashSet::new(),
    };
    let rotate_pages = match parsed.value("rotate-pages") {
        Some(text) => parse_pages(text)?,
        None => HashSet::new(),
    };
    let eink = match parsed.value("eink") {
        Some(spec) => parse_eink(spec)?,
        None => None,
    };

    let mut formats: Vec<String> = Vec::new();
    if parsed.flag("cbz") {
        formats.push("cbz".to_string());
    }
    if parsed.flag("pdf") {
        formats.push("pdf".to_string());
    }
    let clean = parsed.flag("clean");
    if clean && formats.is_empty() {
        eprintln!(
            "{} {}",
            t.tr("cli.error_prefix"),
            t.tr("cli.warning_clean_ignored")
        );
    }

    Ok(CliOptions {
        urls,
        out: PathBuf::from(parsed.value("out").unwrap_or("downloads")),
        render: parsed.flag("render"),
        selector: parsed.value("selector").map(|text| text.to_string()),
        formats,
        clean,
        name: parsed.value("name").map(|text| text.to_string()),
        skip,
        page_from: page_from as usize,
        page_to: page_to as usize,
        rotate: rotate as u32,
        rotate_pages,
        workers: workers as usize,
        retries: retries as usize,
        rate,
        delay,
        eink,
        force: parsed.flag("force"),
        allow_partial: parsed.flag("allow-partial"),
    })
}

fn chapter_name(base: Option<&str>, url: &str, multiple: bool) -> String {
    let slug = slug_for(url);
    match base {
        Some(name) if multiple => safe_name(&format!("{} - {}", name, slug)),
        Some(name) => safe_name(name),
        None => slug,
    }
}

// ------------------------------------------------------------- console sink
struct ProgressState {
    active: bool,
    current: usize,
    total: usize,
    last_draw: Instant,
    last_len: usize,
}

impl ProgressState {
    fn new() -> Self {
        ProgressState {
            active: false,
            current: 0,
            total: 0,
            last_draw: Instant::now() - Duration::from_secs(10),
            last_len: 0,
        }
    }
}

struct Console {
    t: Translator,
    style: Style,
    interactive: bool,
    progress: Mutex<ProgressState>,
}

impl Console {
    fn new(t: Translator, style: Style) -> Self {
        Console {
            t,
            style,
            interactive: style.color,
            progress: Mutex::new(ProgressState::new()),
        }
    }

    fn clear_progress(&self) {
        if !self.interactive {
            return;
        }
        let mut state = self.progress.lock().unwrap();
        if state.active {
            let mut out = std::io::stdout();
            let _ = write!(out, "\r{}\r", " ".repeat(state.last_len));
            let _ = out.flush();
            state.active = false;
            state.last_len = 0;
        }
    }
}

impl Events for Console {
    fn log(&self, level: &str, message: String) {
        self.clear_progress();
        let mut out = std::io::stdout();
        if self.style.color {
            let icon = self.style.level_icon(level);
            let painted = self
                .style
                .paint(&format!("1;{}", self.style.level_code(level)), icon);
            let _ = writeln!(out, "  {} {}", painted, message);
        } else {
            let _ = writeln!(out, "{}", message);
        }
        let _ = out.flush();
    }

    fn total(&self, count: usize) {
        if let Ok(mut state) = self.progress.lock() {
            state.total = count;
        }
    }

    fn progress(&self, current: usize, total: usize) {
        if !self.interactive {
            return;
        }
        let Ok(mut state) = self.progress.lock() else {
            return;
        };
        state.current = current;
        state.total = total.max(1);
        state.active = true;
        let finished = current >= total;
        if !finished && state.last_draw.elapsed() < Duration::from_millis(80) {
            return;
        }
        state.last_draw = Instant::now();
        let bar_width = 24usize;
        let filled = (current.min(total) * bar_width) / total.max(1);
        let bar = format!("{}{}", "█".repeat(filled), "░".repeat(bar_width - filled));
        let counter = format!(" {}/{}", current, total);
        let text_width = bar_width + display_width(&counter);
        let mut out = std::io::stdout();
        if finished {
            let line = format!("  {} {}", self.style.paint("32", &bar), counter);
            let _ = write!(out, "\r{}\n", line);
            state.active = false;
            state.last_len = 0;
        } else {
            let line = format!("  {} {}", self.style.paint("36", &bar), counter);
            let pad = state.last_len.saturating_sub(text_width);
            let _ = write!(out, "\r{}{}", line, " ".repeat(pad));
            state.last_len = text_width;
        }
        let _ = out.flush();
    }
}

// -------------------------------------------------------------------- main
/// Entry point for the command line. Returns the process exit code.
pub fn main(args: Vec<String>) -> i32 {
    let default_translator = Translator::new("en");
    let requested = scan_lang(&args);
    let locale = match requested {
        Some(code) => match resolve_locale(&code) {
            Ok(resolved) => resolved,
            Err(bad) => {
                let available = LANGUAGES
                    .iter()
                    .map(|meta| meta.code)
                    .collect::<Vec<_>>()
                    .join(", ");
                eprintln!(
                    "{} {}",
                    default_translator.tr("cli.error_prefix"),
                    default_translator.trf(
                        "cli.unsupported_locale",
                        &[("locale", bad), ("languages", available)]
                    )
                );
                return 2;
            }
        },
        None => crate::i18n::detect_locale(),
    };
    let t = Translator::new(&locale);
    let style = Style::detect();

    let parsed = match parse_args(&args, &t) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("{} {}", t.tr("cli.error_prefix"), error.localized(&t));
            eprintln!("{}: scanx --help", t.tr("cli.usage_label"));
            return 2;
        }
    };

    if parsed.flag("help") {
        print_help(&t, &style);
        return 0;
    }
    if parsed.flag("version") {
        print_version(&t);
        return 0;
    }
    if parsed.flag("list-languages") {
        print_languages(&t, &style);
        return 0;
    }
    if parsed.flag("check-locales") {
        let problems = crate::i18n::validate_locales();
        if problems.is_empty() {
            println!(
                "locales: ok ({} languages, keys and placeholders match)",
                LANGUAGES.len()
            );
            return 0;
        }
        for problem in problems {
            eprintln!("{}", problem);
        }
        return 1;
    }
    if parsed.flag("gui") {
        return crate::gui::launch(Some(locale));
    }

    let options = match build_options(&parsed, &t) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{} {}", t.tr("cli.error_prefix"), error.localized(&t));
            return 2;
        }
    };

    run(&options, &t, &style)
}

fn run(options: &CliOptions, t: &Translator, style: &Style) -> i32 {
    print_banner(t, style);
    let console = Console::new(t.clone(), *style);

    let interrupted = Arc::new(AtomicBool::new(false));
    {
        let flag = interrupted.clone();
        let _ = ctrlc::set_handler(move || {
            flag.store(true, Ordering::SeqCst);
        });
    }
    let control = Control::new();
    {
        let flag = interrupted.clone();
        let handle = control.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(80));
            if flag.load(Ordering::SeqCst) {
                handle.cancel();
            }
        });
    }

    let total = options.urls.len();
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;

    for (position, url) in options.urls.iter().enumerate() {
        if control.is_cancelled() {
            cancelled = true;
            break;
        }
        if position > 0 && options.delay > 0.0 {
            console.log(
                "info",
                t.trf(
                    "cli.waiting_next",
                    &[("seconds", format!("{:.1}", options.delay))],
                ),
            );
            if control.sleep(options.delay).is_err() {
                cancelled = true;
                break;
            }
        }
        console.log(
            "info",
            t.trf(
                "cli.chapter_header",
                &[
                    ("index", (position + 1).to_string()),
                    ("count", total.to_string()),
                    ("url", url.clone()),
                ],
            ),
        );

        let name = chapter_name(options.name.as_deref(), url, total > 1);
        let mut download = DownloadOptions::new(url, &name, options.out.clone());
        download.render = options.render;
        download.selector = options.selector.clone();
        download.formats = options.formats.clone();
        download.keep_images = !options.clean || options.formats.is_empty();
        download.page_from = options.page_from;
        download.page_to = options.page_to;
        download.skip = options.skip.clone();
        download.angle = options.rotate;
        download.rotate_pages = options.rotate_pages.clone();
        download.workers = options.workers;
        download.retries = options.retries;
        download.rate = options.rate;
        download.eink = options.eink;
        download.skip_existing = !options.force;
        download.allow_partial = options.allow_partial;

        match download_chapter_with_control(&download, &control, &console, t) {
            Ok(result) => {
                if result.status == "incomplete" {
                    failed += 1;
                } else {
                    succeeded += 1;
                }
            }
            Err(error) if error.is_cancelled() => {
                cancelled = true;
                break;
            }
            Err(error) => {
                failed += 1;
                console.log(
                    "error",
                    t.trf(
                        "cli.chapter_error",
                        &[("url", url.clone()), ("error", error.localized(t))],
                    ),
                );
            }
        }
    }

    if cancelled {
        console.log("warning", t.tr("cli.interrupted"));
        return 130;
    }

    console.log(
        if failed == 0 { "success" } else { "warning" },
        t.trf(
            "cli.summary",
            &[
                ("succeeded", succeeded.to_string()),
                ("failed", failed.to_string()),
            ],
        ),
    );
    if failed > 0 {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_expands_numbers() {
        assert_eq!(
            format_pattern("https://example.com/c-{n}", 7).unwrap(),
            "https://example.com/c-7"
        );
        assert_eq!(
            format_pattern("https://example.com/c-{n:03d}.html", 7).unwrap(),
            "https://example.com/c-007.html"
        );
        assert!(format_pattern("https://example.com/c-{x}", 1).is_err());
        assert!(format_pattern("https://example.com/c-{n", 1).is_err());
    }

    #[test]
    fn display_width_counts_wide_characters() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("日本語"), 6);
        assert_eq!(display_width("é"), 1);
    }

    #[test]
    fn wrap_respects_width() {
        let lines = wrap_text("one two three four", 9);
        assert!(lines.iter().all(|line| display_width(line) <= 9));
        assert_eq!(lines.join(" "), "one two three four");
    }
}

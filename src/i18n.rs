//! Localization for ScanX.
//!
//! English (`locales/en.json`) is the single source of truth. Every locale is
//! embedded in the binary at compile time, so an installed `scanx` never
//! depends on external data files. All catalogs share the same keys and the
//! same `{placeholder}` tokens; `scanx --check-locales` verifies this at runtime.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::Value;
use unicode_bidi::{BidiInfo, Level};

pub const DEFAULT_LOCALE: &str = "en";

#[derive(Clone, Copy, Debug)]
pub struct LangMeta {
    pub code: &'static str,
    pub native: &'static str,
    pub english: &'static str,
    pub rtl: bool,
}

/// Order used by the CLI language table and the GUI language selector.
pub const LANGUAGES: [LangMeta; 6] = [
    LangMeta {
        code: "en",
        native: "English",
        english: "English",
        rtl: false,
    },
    LangMeta {
        code: "fr",
        native: "Français",
        english: "French",
        rtl: false,
    },
    LangMeta {
        code: "es",
        native: "Español",
        english: "Spanish",
        rtl: false,
    },
    LangMeta {
        code: "de",
        native: "Deutsch",
        english: "German",
        rtl: false,
    },
    LangMeta {
        code: "ar",
        native: "العربية",
        english: "Arabic",
        rtl: true,
    },
    LangMeta {
        code: "ja",
        native: "日本語",
        english: "Japanese",
        rtl: false,
    },
];

pub fn raw_catalog(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => include_str!("../locales/en.json"),
        "fr" => include_str!("../locales/fr.json"),
        "es" => include_str!("../locales/es.json"),
        "de" => include_str!("../locales/de.json"),
        "ar" => include_str!("../locales/ar.json"),
        "ja" => include_str!("../locales/ja.json"),
        _ => return None,
    })
}

fn parse_catalog(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(raw) else {
        return map;
    };
    for (key, value) in obj {
        if let Value::String(text) = value {
            map.insert(key, text);
        }
    }
    map
}

/// Lower-case and keep the primary language subtag: `fr_FR` → `fr`, `pt-BR` → `pt`.
pub fn normalize_locale(input: &str) -> String {
    let cleaned = input.trim().to_lowercase().replace('_', "-");
    cleaned.split('-').next().unwrap_or("").to_string()
}

pub fn find_language(code: &str) -> Option<LangMeta> {
    let normalized = normalize_locale(code);
    LANGUAGES
        .iter()
        .copied()
        .find(|meta| meta.code == normalized)
}

pub fn language_meta(code: &str) -> LangMeta {
    find_language(code).unwrap_or(LANGUAGES[0])
}

/// Resolve a user supplied code, or return it back when unsupported.
pub fn resolve_locale(code: &str) -> Result<String, String> {
    match find_language(code) {
        Some(meta) => Ok(meta.code.to_string()),
        None => Err(code.to_string()),
    }
}

/// `SCANX_LANG`, then `LC_ALL`, `LC_MESSAGES`, `LANG`, then English.
pub fn detect_locale() -> String {
    for variable in ["SCANX_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(variable) {
            if let Some(meta) = find_language(&value) {
                return meta.code.to_string();
            }
        }
    }
    DEFAULT_LOCALE.to_string()
}

fn fallback_map() -> &'static HashMap<String, String> {
    static FALLBACK: OnceLock<HashMap<String, String>> = OnceLock::new();
    FALLBACK.get_or_init(|| parse_catalog(raw_catalog(DEFAULT_LOCALE).unwrap_or("{}")))
}

/// Replace `{name}` and `{name:spec}` tokens; unknown tokens are left as-is.
pub fn format_template(template: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let token = &after[..end];
                let name = token.split(':').next().unwrap_or(token);
                match params.iter().find(|(key, _)| *key == name) {
                    Some((_, value)) => out.push_str(value),
                    None => {
                        out.push('{');
                        out.push_str(token);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Clone)]
pub struct Translator {
    pub locale: String,
    pub rtl: bool,
    messages: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

impl Translator {
    pub fn new(code: &str) -> Self {
        let locale = resolve_locale(code).unwrap_or_else(|_| DEFAULT_LOCALE.to_string());
        let messages = raw_catalog(&locale).map(parse_catalog).unwrap_or_default();
        Translator {
            rtl: language_meta(&locale).rtl,
            locale,
            messages,
            fallback: fallback_map().clone(),
        }
    }

    pub fn raw(&self, key: &str) -> String {
        if let Some(value) = self.messages.get(key) {
            return value.clone();
        }
        self.fallback
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Translate a message without parameters.
    pub fn tr(&self, key: &str) -> String {
        self.raw(key)
    }

    /// Translate a message and substitute `{placeholder}` tokens.
    pub fn trf(&self, key: &str, params: &[(&str, String)]) -> String {
        format_template(&self.raw(key), params)
    }
}

// ------------------------------------------------------------- validation
fn placeholders(template: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let token = &after[..end];
                let name = token.split(':').next().unwrap_or(token);
                let mut chars = name.chars();
                let valid = chars
                    .next()
                    .map(|c| c.is_ascii_alphabetic() || c == '_')
                    .unwrap_or(false)
                    && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
                if valid {
                    found.push(format!("{{{}}}", token));
                }
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    found.sort();
    found
}

/// Check key, placeholder and non-empty parity against `en.json`.
pub fn validate_locales() -> Vec<String> {
    let mut problems = Vec::new();
    let reference = parse_catalog(raw_catalog(DEFAULT_LOCALE).unwrap_or("{}"));
    if reference.is_empty() {
        problems.push("en.json: empty or invalid catalog".to_string());
        return problems;
    }
    for meta in LANGUAGES.iter() {
        if meta.code == DEFAULT_LOCALE {
            continue;
        }
        let Some(raw) = raw_catalog(meta.code) else {
            problems.push(format!("{}: missing catalog", meta.code));
            continue;
        };
        let catalog = parse_catalog(raw);
        let mut missing: Vec<&String> = reference
            .keys()
            .filter(|k| !catalog.contains_key(*k))
            .collect();
        missing.sort();
        let mut extra: Vec<&String> = catalog
            .keys()
            .filter(|k| !reference.contains_key(*k))
            .collect();
        extra.sort();
        if !missing.is_empty() {
            problems.push(format!("{}: missing keys: {:?}", meta.code, missing));
        }
        if !extra.is_empty() {
            problems.push(format!("{}: extra keys: {:?}", meta.code, extra));
        }
        for (key, english) in reference.iter() {
            let Some(text) = catalog.get(key) else {
                continue;
            };
            if placeholders(text) != placeholders(english) {
                problems.push(format!(
                    "{}: placeholder mismatch for {}: expected {:?}, got {:?}",
                    meta.code,
                    key,
                    placeholders(english),
                    placeholders(text)
                ));
            }
            if text.trim().is_empty() {
                problems.push(format!("{}: empty translation for {}", meta.code, key));
            }
        }
    }
    problems
}

// ----------------------------------------------------- Arabic shaping + bidi
// The GUI draws text with egui, which does not shape Arabic or reorder
// right-to-left runs. Before displaying Arabic text we map letters to their
// presentation forms and reorder each line visually.

/// `(code point, [isolated, final, initial, medial])`; `0` = form does not exist.
const ARABIC_FORMS: [(u32, [u32; 4]); 37] = [
    (0x0621, [0xFE80, 0, 0, 0]),
    (0x0622, [0xFE81, 0xFE82, 0, 0]),
    (0x0623, [0xFE83, 0xFE84, 0, 0]),
    (0x0624, [0xFE85, 0xFE86, 0, 0]),
    (0x0625, [0xFE87, 0xFE88, 0, 0]),
    (0x0626, [0xFE89, 0xFE8A, 0xFE8B, 0xFE8C]),
    (0x0627, [0xFE8D, 0xFE8E, 0, 0]),
    (0x0628, [0xFE8F, 0xFE90, 0xFE91, 0xFE92]),
    (0x0629, [0xFE93, 0xFE94, 0, 0]),
    (0x062A, [0xFE95, 0xFE96, 0xFE97, 0xFE98]),
    (0x062B, [0xFE99, 0xFE9A, 0xFE9B, 0xFE9C]),
    (0x062C, [0xFE9D, 0xFE9E, 0xFE9F, 0xFEA0]),
    (0x062D, [0xFEA1, 0xFEA2, 0xFEA3, 0xFEA4]),
    (0x062E, [0xFEA5, 0xFEA6, 0xFEA7, 0xFEA8]),
    (0x062F, [0xFEA9, 0xFEAA, 0, 0]),
    (0x0630, [0xFEAB, 0xFEAC, 0, 0]),
    (0x0631, [0xFEAD, 0xFEAE, 0, 0]),
    (0x0632, [0xFEAF, 0xFEB0, 0, 0]),
    (0x0633, [0xFEB1, 0xFEB2, 0xFEB3, 0xFEB4]),
    (0x0634, [0xFEB5, 0xFEB6, 0xFEB7, 0xFEB8]),
    (0x0635, [0xFEB9, 0xFEBA, 0xFEBB, 0xFEBC]),
    (0x0636, [0xFEBD, 0xFEBE, 0xFEBF, 0xFEC0]),
    (0x0637, [0xFEC1, 0xFEC2, 0xFEC3, 0xFEC4]),
    (0x0638, [0xFEC5, 0xFEC6, 0xFEC7, 0xFEC8]),
    (0x0639, [0xFEC9, 0xFECA, 0xFECB, 0xFECC]),
    (0x063A, [0xFECD, 0xFECE, 0xFECF, 0xFED0]),
    (0x0641, [0xFED1, 0xFED2, 0xFED3, 0xFED4]),
    (0x0642, [0xFED5, 0xFED6, 0xFED7, 0xFED8]),
    (0x0643, [0xFED9, 0xFEDA, 0xFEDB, 0xFEDC]),
    (0x0644, [0xFEDD, 0xFEDE, 0xFEDF, 0xFEE0]),
    (0x0645, [0xFEE1, 0xFEE2, 0xFEE3, 0xFEE4]),
    (0x0646, [0xFEE5, 0xFEE6, 0xFEE7, 0xFEE8]),
    (0x0647, [0xFEE9, 0xFEEA, 0xFEEB, 0xFEEC]),
    (0x0648, [0xFEED, 0xFEEE, 0, 0]),
    (0x0649, [0xFEEF, 0xFEF0, 0, 0]),
    (0x064A, [0xFEF1, 0xFEF2, 0xFEF3, 0xFEF4]),
    // Tatweel keeps its shape and joins on both sides (handled as a letter).
    (0x0640, [0x0640, 0x0640, 0x0640, 0x0640]),
];

fn arabic_forms(ch: char) -> Option<[u32; 4]> {
    let code = ch as u32;
    ARABIC_FORMS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, forms)| *forms)
}

/// Harakat, shadda, sukun and the other Arabic combining marks: they never
/// join and stay attached to the letter they follow.
pub fn is_arabic_mark(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7
            | 0x06E8
            | 0x06EA..=0x06ED
    )
}

fn joins_previous(ch: char) -> bool {
    arabic_forms(ch).map(|f| f[1] != 0).unwrap_or(false)
}

fn joins_next(ch: char) -> bool {
    arabic_forms(ch).map(|f| f[2] != 0).unwrap_or(false)
}

fn code_to_char(code: u32, fallback: char) -> char {
    char::from_u32(code).unwrap_or(fallback)
}

/// Next letter after `from`, skipping diacritics.
fn next_base(chars: &[char], from: usize) -> Option<(usize, char)> {
    (from..chars.len())
        .map(|index| (index, chars[index]))
        .find(|(_, ch)| !is_arabic_mark(*ch))
}

/// Previous letter before `before`, skipping diacritics.
fn prev_base(chars: &[char], before: usize) -> Option<char> {
    chars[..before]
        .iter()
        .rev()
        .copied()
        .find(|ch| !is_arabic_mark(*ch))
}

/// Lam + Alef ligatures: `[isolated, final]` for آ أ إ ا.
fn lam_alef(alef: char) -> Option<[u32; 2]> {
    Some(match alef {
        '\u{0622}' => [0xFEF5, 0xFEF6],
        '\u{0623}' => [0xFEF7, 0xFEF8],
        '\u{0625}' => [0xFEF9, 0xFEFA],
        '\u{0627}' => [0xFEFB, 0xFEFC],
        _ => return None,
    })
}

/// Replace Arabic letters with their contextual presentation forms (Unicode
/// block FExx). Diacritics are skipped when deciding whether two letters join
/// but are kept in the output, attached to their letter.
pub fn shape_arabic(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() * 2);
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if is_arabic_mark(ch) {
            out.push(ch);
            index += 1;
            continue;
        }
        if ch == 'ل' {
            if let Some((next_index, next)) = next_base(&chars, index + 1) {
                if let Some(forms) = lam_alef(next) {
                    let prev_connects = prev_base(&chars, index).map(joins_next).unwrap_or(false);
                    let code = if prev_connects { forms[1] } else { forms[0] };
                    out.push(code_to_char(code, ch));
                    // Keep any diacritics that sat between the lam and the alef.
                    for mark in &chars[index + 1..next_index] {
                        out.push(*mark);
                    }
                    index = next_index + 1;
                    continue;
                }
            }
        }
        match arabic_forms(ch) {
            Some(forms) => {
                let prev_connects = prev_base(&chars, index).map(joins_next).unwrap_or(false);
                let next_connects = next_base(&chars, index + 1)
                    .map(|(_, next)| joins_previous(next))
                    .unwrap_or(false);
                let connects_next = forms[2] != 0 && next_connects;
                let code = match (prev_connects, connects_next) {
                    (true, true) => forms[3],
                    (true, false) => forms[1],
                    (false, true) => forms[2],
                    (false, false) => forms[0],
                };
                let code = if code != 0 { code } else { forms[0] };
                out.push(code_to_char(code, ch));
            }
            None => out.push(ch),
        }
        index += 1;
    }
    out
}

pub fn contains_arabic(text: &str) -> bool {
    text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
}

/// Bracket mirroring (bidi rule L4). `unicode-bidi` only computes levels and
/// run order; the renderer has to swap paired punctuation inside RTL runs.
fn mirror(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '⟨' => '⟩',
        '⟩' => '⟨',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        '≤' => '≥',
        '≥' => '≤',
        other => other,
    }
}

/// Reverse one right-to-left run for left-to-right drawing. Letters followed
/// by diacritics form one cluster so marks stay on their letter, and paired
/// brackets are mirrored (bidi rule L4). `unicode-bidi` only hands back the
/// runs; reversing and mirroring them is the renderer's job.
fn reverse_rtl(text: &str) -> String {
    let mut clusters: Vec<String> = Vec::new();
    for ch in text.chars() {
        if is_arabic_mark(ch) {
            match clusters.last_mut() {
                Some(last) => last.push(ch),
                None => clusters.push(ch.to_string()),
            }
        } else {
            clusters.push(mirror(ch).to_string());
        }
    }
    clusters.into_iter().rev().collect()
}

/// Visually reorder one logical line for egui, which draws glyphs strictly
/// left to right: runs come back in visual order (bidi rule L2). Runs at an
/// odd (right-to-left) level are reversed and mirrored; runs at an even level
/// (Latin words such as `CBZ`, numbers such as `1,5,10`) are already in
/// reading order and are copied unchanged.
fn reorder_line(line: &str) -> String {
    if line.is_empty() {
        return String::new();
    }
    let bidi = BidiInfo::new(line, Some(Level::rtl()));
    let Some(para) = bidi.paragraphs.first() else {
        return line.to_string();
    };
    let (levels, runs) = bidi.visual_runs(para, para.range.clone());
    let mut out = String::with_capacity(line.len() + 8);
    for run in runs {
        let slice = &line[run.clone()];
        if levels[run.start].is_rtl() {
            out.push_str(&reverse_rtl(slice));
        } else {
            out.push_str(slice);
        }
    }
    out
}

/// Presentation-form + visually ordered text for widgets that draw left-to-right.
/// Text without Arabic letters is returned unchanged.
pub fn shape_display(text: &str) -> String {
    if !contains_arabic(text) {
        return text.to_string();
    }
    let shaped = shape_arabic(text);
    shaped
        .split('\n')
        .map(reorder_line)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_word_is_joined_and_reversed_for_egui() {
        // داكن: dal isolated, alef isolated, kaf initial, noon final, drawn
        // left to right in visual order (noon first).
        assert_eq!(shape_display("داكن"), "\u{FEE6}\u{FEDB}\u{FE8D}\u{FEA9}");
        // Connected letters inside one word (العربية).
        let word = shape_display("العربية");
        assert_eq!(word.chars().count(), 7);
        assert!(word.starts_with('\u{FE94}')); // final teh marbuta first
        assert!(word.ends_with('\u{FE8D}')); // isolated alef last
    }

    #[test]
    fn mixed_text_keeps_latin_runs_and_mirrors_parentheses() {
        // Visual order left to right: "(ar)", a space, the Arabic word.
        let text = shape_display("العربية (ar)");
        assert!(text.starts_with("(ar) "), "got {:?}", text);
        assert!(text.ends_with('\u{FE8D}'), "got {:?}", text);
        let js = shape_display("تشغيل (JavaScript)");
        assert!(js.contains("(JavaScript)"), "got {:?}", js);
        let example = shape_display("مثال (1)");
        assert!(example.contains("(1)"), "got {:?}", example);
    }

    #[test]
    fn numbers_stay_in_logical_order() {
        // Digits in an Arabic sentence are isolated by the bidi algorithm as
        // left-to-right (even level) runs, so `1,5,10` keeps its reading order
        // and is never turned into `01,5,1`. The `-` between two numbers
        // resolves as an Arabic separator, so the line reads right to left as
        // "مثل: 1,5,10-12".
        let text = shape_display("مثل: 1,5,10-12");
        assert!(text.contains("1,5,10"), "got {:?}", text);
        assert!(text.contains("12"), "got {:?}", text);
        assert!(!text.contains("01,5,1"), "digit order broken: {:?}", text);
        assert!(text.ends_with(" :ﻞﺜﻣ"), "got {:?}", text);
        // Without the hyphen the whole number list is one left-to-right run.
        let plain = shape_display("مثال: 1,5,10");
        assert!(plain.starts_with("1,5,10 "), "got {:?}", plain);
    }

    #[test]
    fn lam_alef_ligature_and_diacritics() {
        assert_eq!(shape_display("لا"), "\u{FEFB}");
        // The kasra/shadda after za must stay on the za after reordering.
        let text = shape_display("نزِّل");
        let chars: Vec<char> = text.chars().collect();
        let za = chars
            .iter()
            .position(|c| *c == '\u{FEB0}')
            .expect("final za");
        assert!(chars[za + 1..].iter().take(2).all(|c| is_arabic_mark(*c)));
    }

    #[test]
    fn latin_text_is_untouched() {
        for plain in ["ScanX", "CBZ", "1,5,10-12", "downloads/chapter.cbz", ""] {
            assert_eq!(shape_display(plain), plain);
        }
    }

    #[test]
    fn shaped_output_contains_no_joining_letters() {
        // Every Arabic letter that has presentation forms must be replaced, so
        // egui never receives a context-dependent letter.
        for text in [
            "داكن",
            "فتح CBZ...",
            "الصيغة: CBZ PDF صور فقط",
            "مجلد الإخراج",
        ] {
            let shaped = shape_display(text);
            assert!(
                !shaped.chars().any(|c| arabic_forms(c).is_some()),
                "unshaped letter left in {:?}",
                shaped
            );
        }
    }
}

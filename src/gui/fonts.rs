//! System font discovery for the desktop window.
//!
//! egui ships with Latin and emoji fonts only. To draw Japanese and Arabic
//! (shaped presentation forms) text we look for suitable fonts already
//! installed on the machine and register them as fallbacks. If nothing is
//! found the window still runs with egui's built-in fonts.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use eframe::egui;

const MAX_FONTS: usize = 6;
const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_VISITED: usize = 6000;

struct FoundFont {
    path: PathBuf,
    score: i32,
}

/// Fonts that cover Japanese, Chinese, Arabic or several scripts at once.
const GOOD_NAMES: [(&str, i32); 13] = [
    ("notosanscjk", 90),
    ("sourcehansans", 85),
    ("notosansjp", 85),
    ("notosanssc", 80),
    ("notosansarabic", 82),
    ("notonaskharabic", 80),
    ("notosans-regular", 70),
    ("notosans_regular", 70),
    ("droidsansfallback", 75),
    ("arialuni", 80),
    ("unifont", 60),
    ("sarasa", 75),
    ("notosans", 55),
];

const MORE_NAMES: [(&str, i32); 16] = [
    ("yugoth", 70),
    ("meiryo", 70),
    ("msgothic", 65),
    ("msyh", 65),
    ("simsun", 60),
    ("pingfang", 70),
    ("hiragino", 65),
    ("wenquanyi", 60),
    ("wqy", 60),
    ("dejavusans", 55),
    ("freesans", 50),
    ("liberationsans", 45),
    ("tahoma", 50),
    ("segoeui", 45),
    ("arial", 40),
    ("amiri", 55),
];

fn score_name(file_stem: &str) -> i32 {
    let lower = file_stem.to_ascii_lowercase();
    if lower.contains("bold")
        || lower.contains("italic")
        || lower.contains("oblique")
        || lower.contains("mono")
    {
        return -100;
    }
    if lower.contains("emoji")
        || lower.contains("symbol")
        || lower.contains("dingbat")
        || lower.contains("icon")
    {
        return -100;
    }
    let mut best = -1;
    for (needle, score) in GOOD_NAMES.iter().chain(MORE_NAMES.iter()) {
        if score > &0 && lower.contains(needle) {
            best = best.max(*score);
        }
    }
    if lower.contains("noto") && lower.contains("cjk") {
        best = best.max(90);
    }
    if lower.contains("noto") && lower.contains("arab") {
        best = best.max(85);
    }
    if lower.contains("cjk")
        || lower.contains("hei")
        || lower.contains("gothic")
        || lower.contains("mincho")
    {
        best = best.max(60);
    }
    best
}

fn is_font_file(path: &Path) -> bool {
    match path.extension().and_then(|value| value.to_str()) {
        Some(ext) => matches!(
            ext.to_ascii_lowercase().as_str(),
            "ttf" | "otf" | "ttc" | "otc"
        ),
        None => false,
    }
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "windows") {
        if let Some(windir) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        }
        dirs.push(PathBuf::from("C:\\Windows\\Fonts"));
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(
                PathBuf::from(local)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"),
            );
        }
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library").join("Fonts"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(
                PathBuf::from(&home)
                    .join(".local")
                    .join("share")
                    .join("fonts"),
            );
            dirs.push(PathBuf::from(&home).join(".fonts"));
        }
    }
    dirs
}

fn scan_dir(dir: &Path, depth: usize, visited: &mut usize, found: &mut Vec<FoundFont>) {
    if depth > 4 || *visited > MAX_VISITED {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if *visited > MAX_VISITED {
            return;
        }
        *visited += 1;
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            scan_dir(&path, depth + 1, visited, found);
        } else if kind.is_file() && is_font_file(&path) {
            let stem = path
                .file_stem()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default();
            let score = score_name(&stem);
            if score > 0 {
                found.push(FoundFont { path, score });
            }
        }
    }
}

fn discover() -> Vec<(String, Vec<u8>, u32)> {
    let mut found: Vec<FoundFont> = Vec::new();
    let mut visited = 0usize;
    for dir in font_dirs() {
        if dir.is_dir() {
            scan_dir(&dir, 0, &mut visited, &mut found);
        }
    }
    found.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    found.dedup_by(|a, b| a.path == b.path);
    let mut loaded: Vec<(String, Vec<u8>, u32)> = Vec::new();
    let mut total = 0u64;
    for candidate in found {
        if loaded.len() >= MAX_FONTS || total >= MAX_TOTAL_BYTES {
            break;
        }
        let Ok(meta) = std::fs::metadata(&candidate.path) else {
            continue;
        };
        if meta.len() < 1024 || total + meta.len() > MAX_TOTAL_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&candidate.path) else {
            continue;
        };
        total += bytes.len() as u64;
        let name = candidate
            .path
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        // TrueType collections (.ttc) hold several faces; face 0 is the regular one.
        loaded.push((name, bytes, 0));
    }
    loaded
}

fn fonts() -> &'static Vec<(String, Vec<u8>, u32)> {
    static FONTS: OnceLock<Vec<(String, Vec<u8>, u32)>> = OnceLock::new();
    FONTS.get_or_init(discover)
}

/// Register installed system fonts as fallbacks for the proportional family.
pub fn install(ctx: &egui::Context) {
    let available = fonts();
    if available.is_empty() {
        return;
    }
    let mut definitions = egui::FontDefinitions::default();
    for (position, (_name, bytes, index)) in available.iter().enumerate() {
        let key = format!("scanx-system-{}", position);
        let data = egui::FontData {
            index: *index,
            ..egui::FontData::from_owned(bytes.clone())
        };
        definitions.font_data.insert(key.clone(), data.into());
        definitions
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push(key);
    }
    ctx.set_fonts(definitions);
}

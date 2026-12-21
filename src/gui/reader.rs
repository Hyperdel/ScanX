//! Reader preview state: page images decoded for the window, the texture
//! cache, and opening existing CBZ archives.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

/// Pages shown in the window are downscaled to at most this size, which keeps
/// memory reasonable for long chapters while staying sharp in the reader.
pub const MAX_WIDTH: u32 = 760;
pub const MAX_HEIGHT: u32 = 1080;

/// Resize one decoded image to preview size and convert it for egui.
pub fn fit_image(image: image::DynamicImage) -> ColorImage {
    let (width, height) = (image.width(), image.height());
    let scaled = if width > MAX_WIDTH || height > MAX_HEIGHT {
        image.resize(MAX_WIDTH, MAX_HEIGHT, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = scaled.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
}

/// Decode an image file (JPEG, PNG, GIF or WebP) for the preview.
pub fn decode_file(path: &Path) -> Option<ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    decode_bytes(&bytes)
}

pub fn decode_bytes(bytes: &[u8]) -> Option<ColorImage> {
    image::load_from_memory(bytes).ok().map(fit_image)
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    matches!(ext, "jpg" | "jpeg" | "png" | "gif" | "webp")
}

fn is_junk(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("__macosx/") || lower.contains("/__macosx/") {
        return true;
    }
    let base = lower.rsplit('/').next().unwrap_or("");
    base.starts_with('.') || base.starts_with('~')
}

/// Read the readable image pages of a CBZ archive, in file-name order.
pub fn load_cbz(path: &Path) -> Result<(String, Vec<ColorImage>), String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut entries: Vec<(String, usize)> = Vec::new();
    for position in 0..archive.len() {
        let item = archive
            .by_index(position)
            .map_err(|error| error.to_string())?;
        if item.is_dir() {
            continue;
        }
        let name = item.name().to_string();
        if is_junk(&name) || !is_image_name(&name) {
            continue;
        }
        entries.push((name, position));
    }
    entries.sort_by(|left, right| {
        left.0
            .to_ascii_lowercase()
            .cmp(&right.0.to_ascii_lowercase())
            .then_with(|| left.0.cmp(&right.0))
    });
    let mut pages: Vec<ColorImage> = Vec::new();
    for (_name, position) in entries {
        let mut item = archive
            .by_index(position)
            .map_err(|error| error.to_string())?;
        let mut bytes: Vec<u8> = Vec::with_capacity(item.size() as usize);
        if item.read_to_end(&mut bytes).is_err() {
            continue;
        }
        if let Some(page) = decode_bytes(&bytes) {
            pages.push(page);
        }
    }
    let title = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    Ok((title, pages))
}

pub struct Reader {
    pub title: String,
    pub pages: Vec<ColorImage>,
    pub index: usize,
    textures: HashMap<usize, TextureHandle>,
}

impl Reader {
    pub fn new() -> Self {
        Reader {
            title: String::new(),
            pages: Vec::new(),
            index: 0,
            textures: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// Replace the shown chapter. Existing textures are dropped.
    pub fn set(&mut self, title: String, pages: Vec<ColorImage>) {
        self.title = title;
        self.pages = pages;
        self.index = 0;
        self.textures.clear();
    }

    pub fn clear(&mut self) {
        self.set(String::new(), Vec::new());
    }

    /// Move back by `step` pages; returns true when the index changed.
    pub fn previous(&mut self, step: usize) -> bool {
        let before = self.index;
        self.index = self.index.saturating_sub(step.max(1));
        self.index != before
    }

    /// Move forward by `step` pages; returns true when the index changed.
    pub fn next(&mut self, step: usize) -> bool {
        if self.pages.is_empty() {
            return false;
        }
        let before = self.index;
        let last = self.pages.len() - 1;
        self.index = (self.index + step.max(1)).min(last);
        self.index != before
    }

    /// Go to an explicit page index, clamped to the available pages.
    pub fn go_to(&mut self, index: usize) -> bool {
        if self.pages.is_empty() {
            return false;
        }
        let before = self.index;
        self.index = index.min(self.pages.len() - 1);
        self.index != before
    }

    /// Upload a page to the GPU once and reuse the texture afterwards.
    pub fn texture(&mut self, ctx: &egui::Context, index: usize) -> Option<TextureHandle> {
        if index >= self.pages.len() {
            return None;
        }
        if let Some(handle) = self.textures.get(&index) {
            return Some(handle.clone());
        }
        let handle = ctx.load_texture(
            format!("scanx-page-{}", index),
            self.pages[index].clone(),
            TextureOptions::LINEAR,
        );
        self.textures.insert(index, handle.clone());
        Some(handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_clamps_to_available_pages() {
        let image = ColorImage::new([2, 2], egui::Color32::WHITE);
        let mut reader = Reader::new();
        reader.set(
            "sample".to_string(),
            vec![image.clone(), image.clone(), image.clone()],
        );
        assert_eq!(reader.index, 0);
        assert!(!reader.previous(1));
        assert!(reader.next(2));
        assert_eq!(reader.index, 2);
        assert!(!reader.next(1));
        assert!(reader.previous(1));
        assert_eq!(reader.index, 1);
        assert!(reader.go_to(99));
        assert_eq!(reader.index, 2);
    }

    #[test]
    fn junk_and_image_names() {
        assert!(is_image_name("pages/001.JPG"));
        assert!(is_image_name("002.webp"));
        assert!(!is_image_name("ComicInfo.xml"));
        assert!(is_junk("__MACOSX/pages/._001.jpg"));
        assert!(is_junk(".hidden.jpg"));
    }
}

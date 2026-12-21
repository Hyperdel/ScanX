//! Minimal single-purpose PDF writer.
//!
//! Each page is one JPEG image drawn over the full page (DCTDecode). This is
//! exactly what a comic, manga or BD PDF needs, and avoids pulling a large PDF crate
//! into the build.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::ImageReader;

struct PdfPage {
    width: u32,
    height: u32,
    jpeg: Vec<u8>,
}

fn encode_jpeg(path: &Path, quality: u8) -> Result<PdfPage, String> {
    let reader = ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let image = reader.decode().map_err(|e| e.to_string())?;
    let rgb = image.to_rgb8();
    let (width, height) = (rgb.width(), rgb.height());
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, quality);
    encoder
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(PdfPage {
        width,
        height,
        jpeg,
    })
}

fn push_object(buffer: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &[u8]) {
    while offsets.len() <= id {
        offsets.push(0);
    }
    offsets[id] = buffer.len();
    buffer.extend_from_slice(format!("{} 0 obj\n", id).as_bytes());
    buffer.extend_from_slice(body);
    buffer.extend_from_slice(b"\nendobj\n");
}

/// Create a PDF from `files`. Unreadable pages are reported through `on_skip`.
/// Returns `false` when no page could be read.
pub fn write_pdf(files: &[PathBuf], out: &Path, on_skip: &mut dyn FnMut(&str, String)) -> bool {
    let mut pages: Vec<PdfPage> = Vec::new();
    for file in files {
        match encode_jpeg(file, 92) {
            Ok(page) => pages.push(page),
            Err(error) => on_skip(
                &file
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                error,
            ),
        }
    }
    if pages.is_empty() {
        return false;
    }

    // Objects: 1 = catalog, 2 = page tree, then three objects per page.
    let mut buffer: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets: Vec<usize> = vec![0];

    let mut kids: Vec<String> = Vec::new();
    let mut page_bodies: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut contents: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut images: Vec<(usize, Vec<u8>, Vec<u8>)> = Vec::new();

    for (index, page) in pages.iter().enumerate() {
        let page_id = 3 + index * 3;
        let content_id = page_id + 1;
        let image_id = page_id + 2;
        kids.push(format!("{} 0 R", page_id));

        let page_body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>",
            page.width, page.height, image_id, content_id
        );
        page_bodies.push((page_id, page_body.into_bytes()));

        let stream = format!("q {} 0 0 {} 0 0 cm /Im0 Do Q\n", page.width, page.height);
        let content_body = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        );
        contents.push((content_id, content_body.into_bytes()));

        let image_dict = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            page.width,
            page.height,
            page.jpeg.len()
        );
        images.push((image_id, image_dict.into_bytes(), page.jpeg.clone()));
    }

    let total_objects = 2 + pages.len() * 3;

    push_object(
        &mut buffer,
        &mut offsets,
        1,
        b"<< /Type /Catalog /Pages 2 0 R >>",
    );
    let pages_body = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    );
    push_object(&mut buffer, &mut offsets, 2, pages_body.as_bytes());
    for (id, body) in page_bodies {
        push_object(&mut buffer, &mut offsets, id, &body);
    }
    for (id, body) in contents {
        push_object(&mut buffer, &mut offsets, id, &body);
    }
    for (id, dict, jpeg) in images {
        while offsets.len() <= id {
            offsets.push(0);
        }
        offsets[id] = buffer.len();
        buffer.extend_from_slice(format!("{} 0 obj\n", id).as_bytes());
        buffer.extend_from_slice(&dict);
        buffer.extend_from_slice(&jpeg);
        buffer.extend_from_slice(b"\nendstream\nendobj\n");
    }

    let xref_offset = buffer.len();
    buffer.extend_from_slice(format!("xref\n0 {}\n", total_objects + 1).as_bytes());
    buffer.extend_from_slice(b"0000000000 65535 f \n");
    for id in 1..=total_objects {
        let offset = offsets.get(id).copied().unwrap_or(0);
        buffer.extend_from_slice(format!("{:010} 00000 n \n", offset).as_bytes());
    }
    buffer.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            total_objects + 1,
            xref_offset
        )
        .as_bytes(),
    );

    let tmp = part_path(out);
    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(&buffer)?;
        file.sync_all().ok();
        Ok(())
    })();
    match write_result {
        Ok(()) => match fs::rename(&tmp, out) {
            Ok(()) => true,
            Err(_) => {
                let _ = fs::remove_file(&tmp);
                false
            }
        },
        Err(_) => {
            let _ = fs::remove_file(&tmp);
            false
        }
    }
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

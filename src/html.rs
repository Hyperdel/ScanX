//! Minimal, dependency-free HTML scanner and CSS selector matcher.
//!
//! The downloader only needs three things from a chapter page: the `<img>`
//! tags, their lazy-loading attributes and enough of the element tree to tell
//! which images belong to the reader container. A small tokenizer is enough for
//! that and keeps the build free of heavy HTML parser dependencies.

use std::sync::Arc;

use url::Url;

use crate::core::ScanError;

const LAZY_ATTRS: [&str; 6] = [
    "data-src",
    "data-lazy-src",
    "data-original",
    "data-url",
    "data-cfsrc",
    "src",
];
const BAD_WORDS: [&str; 10] = [
    "logo", "icon", "avatar", "banner", "sprite", "advert", "/ads/", "favicon", "button", "loading",
];
const VOID_TAGS: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const RAW_TEXT_TAGS: [&str; 4] = ["script", "style", "textarea", "title"];

#[derive(Debug, Clone)]
pub struct Tag {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub classes: Vec<String>,
    pub id: String,
}

impl Tag {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

struct OpenTag {
    tag: Tag,
}

type Shared<T> = Arc<T>;

struct Candidate {
    url: String,
    tag: Shared<Tag>,
    /// Ancestors from the document root down to the direct parent.
    chain: Vec<Shared<OpenTag>>,
}

fn decode_entities(value: &str) -> String {
    if !value.contains('&') {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        let mut replaced = false;
        if let Some(end) = after.find(';').filter(|end| *end <= 10) {
            let entity = &after[..end];
            let text: Option<String> = match entity {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" => Some("'".to_string()),
                "nbsp" => Some("\u{a0}".to_string()),
                _ => {
                    let code = if let Some(hex) = entity
                        .strip_prefix("#x")
                        .or_else(|| entity.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16).ok()
                    } else if let Some(dec) = entity.strip_prefix('#') {
                        dec.parse::<u32>().ok()
                    } else {
                        None
                    };
                    code.and_then(char::from_u32).map(|c| c.to_string())
                }
            };
            if let Some(text) = text {
                out.push_str(&text);
                rest = &after[end + 1..];
                replaced = true;
            }
        }
        if !replaced {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn find_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(open) => {
                if byte == open {
                    quote = None;
                }
            }
            None => {
                if byte == b'"' || byte == b'\'' {
                    quote = Some(byte);
                } else if byte == b'>' {
                    return Some(index);
                }
            }
        }
        index += 1;
    }
    None
}

fn parse_tag(inner: &str) -> (String, Vec<(String, String)>) {
    let bytes = inner.as_bytes();
    let len = bytes.len();
    let mut index = 0;
    while index < len && !bytes[index].is_ascii_whitespace() && bytes[index] != b'/' {
        index += 1;
    }
    let name = inner[..index].to_ascii_lowercase();
    let mut attrs: Vec<(String, String)> = Vec::new();
    while index < len {
        while index < len && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= len {
            break;
        }
        let start = index;
        while index < len
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        if index == start {
            index += 1;
            continue;
        }
        let attr_name = inner[start..index].to_ascii_lowercase();
        while index < len && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < len && bytes[index] == b'=' {
            index += 1;
            while index < len && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < len && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < len && bytes[index] != quote {
                    index += 1;
                }
                value = decode_entities(&inner[value_start..index]);
                if index < len {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < len && !bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                value = decode_entities(&inner[value_start..index]);
            }
        }
        if !attrs.iter().any(|(key, _)| *key == attr_name) {
            attrs.push((attr_name, value));
        }
    }
    (name, attrs)
}

fn scan(html: &str, base: &Url) -> Vec<Candidate> {
    let bytes = html.as_bytes();
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut stack: Vec<Shared<OpenTag>> = Vec::new();
    let mut index = 0usize;

    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let rest = &html[index..];
        if rest.starts_with("<!--") {
            match rest[4..].find("-->") {
                Some(end) => {
                    index = index + 4 + end + 3;
                    continue;
                }
                None => break,
            }
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            match find_tag_end(bytes, index + 2) {
                Some(end) => {
                    index = end + 1;
                    continue;
                }
                None => break,
            }
        }
        let Some(end) = find_tag_end(bytes, index + 1) else {
            break;
        };
        let inner = &html[index + 1..end];
        index = end + 1;
        let trimmed = inner.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Closing tag: pop back to the matching open element.
        if let Some(closing) = trimmed.strip_prefix('/') {
            let name = closing
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if let Some(position) = stack.iter().rposition(|open| open.tag.name == name) {
                stack.truncate(position);
            }
            continue;
        }
        if trimmed.starts_with('!') || trimmed.starts_with('?') {
            continue;
        }

        let self_closing = trimmed.ends_with('/');
        let (name, attrs) = parse_tag(trimmed);
        if name.is_empty() || !name.as_bytes()[0].is_ascii_alphabetic() {
            continue;
        }
        let class_attr = attrs
            .iter()
            .find(|(key, _)| key == "class")
            .map(|(_, value)| value.as_str())
            .unwrap_or("");
        let classes: Vec<String> = class_attr
            .split_whitespace()
            .map(|item| item.to_ascii_lowercase())
            .collect();
        let id = attrs
            .iter()
            .find(|(key, _)| key == "id")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        let tag = Arc::new(Tag {
            name: name.clone(),
            attrs,
            classes,
            id,
        });

        if name == "img" {
            if let Some(url) = img_url(&tag, base) {
                candidates.push(Candidate {
                    url,
                    tag: tag.clone(),
                    chain: stack.clone(),
                });
            }
            continue;
        }
        if VOID_TAGS.contains(&name.as_str()) || self_closing {
            continue;
        }
        if RAW_TEXT_TAGS.contains(&name.as_str()) {
            // Skip raw text (JavaScript, CSS, …) up to the matching closing tag.
            let lower = html[index..].to_ascii_lowercase();
            let needle = format!("</{}", name);
            if let Some(position) = lower.find(&needle) {
                match find_tag_end(bytes, index + position + 2) {
                    Some(tag_end) => index = tag_end + 1,
                    None => index = bytes.len(),
                }
            } else {
                index = bytes.len();
            }
            continue;
        }
        stack.push(Arc::new(OpenTag {
            tag: (*tag).clone(),
        }));
    }
    candidates
}

fn join(base: &Url, raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with("data:") {
        return None;
    }
    let joined = base.join(raw).ok()?;
    match joined.scheme() {
        "http" | "https" => Some(joined.to_string()),
        _ => None,
    }
}

/// Page image URL from lazy-loading attributes, `srcset`, or `src`.
pub fn img_url(tag: &Tag, base: &Url) -> Option<String> {
    for attribute in LAZY_ATTRS {
        if let Some(value) = tag.attr(attribute) {
            let value = value.trim();
            if !value.is_empty() && !value.starts_with("data:") {
                return join(base, value);
            }
        }
    }
    if let Some(srcset) = tag.attr("srcset") {
        if let Some(last) = srcset.split(',').last() {
            if let Some(candidate) = last.split_whitespace().next() {
                return join(base, candidate);
            }
        }
    }
    None
}

/// Reject SVGs, icons/logos/ads and small thumbnails.
pub fn looks_like_page(tag: &Tag, url: &str) -> bool {
    let low = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if low.ends_with(".svg") || BAD_WORDS.iter().any(|word| low.contains(word)) {
        return false;
    }
    for dimension in ["width", "height"] {
        if let Some(value) = tag.attr(dimension) {
            let cleaned = value.trim().trim_end_matches("px").trim();
            if let Ok(number) = cleaned.parse::<u32>() {
                if number < 200 {
                    return false;
                }
            }
        }
    }
    true
}

// ------------------------------------------------------------- CSS selectors
#[derive(Debug, Clone)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

fn parse_compound(text: &str) -> Result<Compound, String> {
    let mut compound = Compound {
        tag: None,
        id: None,
        classes: Vec::new(),
        attrs: Vec::new(),
    };
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'.' || byte == b'#' {
            let start = index + 1;
            let mut end = start;
            while end < bytes.len() && is_ident_byte(bytes[end]) {
                end += 1;
            }
            if end == start {
                return Err(format!("expected a name after '{}'", byte as char));
            }
            let name = text[start..end].to_ascii_lowercase();
            if byte == b'.' {
                compound.classes.push(name);
            } else {
                compound.id = Some(name);
            }
            index = end;
        } else if byte == b'[' {
            let Some(close) = text[index + 1..].find(']') else {
                return Err("unclosed '['".to_string());
            };
            let inner = text[index + 1..index + 1 + close].trim();
            index = index + 1 + close + 1;
            let (name, value) = match inner.find('=') {
                Some(eq) => {
                    let name = inner[..eq].trim().to_ascii_lowercase();
                    let raw = inner[eq + 1..]
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'')
                        .to_string();
                    (name, Some(raw))
                }
                None => (inner.to_ascii_lowercase(), None),
            };
            if name.is_empty() {
                return Err("empty attribute selector".to_string());
            }
            compound.attrs.push((name, value));
        } else if byte == b'*' {
            if compound.tag.is_some() {
                return Err(format!("unexpected token in selector: {}", text));
            }
            compound.tag = Some("*".to_string());
            index += 1;
        } else if byte.is_ascii_alphabetic() || byte == b'-' || byte == b'_' {
            let start = index;
            let mut end = index;
            while end < bytes.len() && is_ident_byte(bytes[end]) {
                end += 1;
            }
            if compound.tag.is_some() {
                return Err(format!("unexpected token in selector: {}", text));
            }
            compound.tag = Some(text[start..end].to_ascii_lowercase());
            index = end;
        } else {
            return Err(format!(
                "unsupported selector syntax near '{}'",
                &text[index..]
            ));
        }
    }
    if compound.tag.is_none()
        && compound.id.is_none()
        && compound.classes.is_empty()
        && compound.attrs.is_empty()
    {
        return Err("empty selector part".to_string());
    }
    Ok(compound)
}

fn parse_selector_list(selector: &str) -> Result<Vec<Vec<Compound>>, String> {
    let mut selectors = Vec::new();
    for alternative in selector.split(',') {
        let parts: Vec<&str> = alternative.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        let mut compounds = Vec::with_capacity(parts.len());
        for part in parts {
            compounds.push(parse_compound(part)?);
        }
        selectors.push(compounds);
    }
    if selectors.is_empty() {
        return Err("empty selector".to_string());
    }
    Ok(selectors)
}

fn matches(compound: &Compound, tag: &Tag) -> bool {
    if let Some(expected) = &compound.tag {
        if expected != "*" && *expected != tag.name {
            return false;
        }
    }
    if let Some(id) = &compound.id {
        if tag.id != *id {
            return false;
        }
    }
    for class in &compound.classes {
        if !tag.classes.iter().any(|item| item == class) {
            return false;
        }
    }
    for (name, expected) in &compound.attrs {
        match tag.attr(name) {
            None => return false,
            Some(value) => {
                if let Some(expected) = expected {
                    if value != expected {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn matches_any(selectors: &[Vec<Compound>], tag: &Tag, ancestors_nearest_first: &[&Tag]) -> bool {
    selectors.iter().any(|parts| {
        let Some((last, rest)) = parts.split_last() else {
            return false;
        };
        if !matches(last, tag) {
            return false;
        }
        let mut cursor = 0usize;
        for part in rest.iter().rev() {
            let mut found = false;
            while cursor < ancestors_nearest_first.len() {
                let candidate = ancestors_nearest_first[cursor];
                cursor += 1;
                if matches(part, candidate) {
                    found = true;
                    break;
                }
            }
            if !found {
                return false;
            }
        }
        true
    })
}

fn push_unique(out: &mut Vec<String>, url: String) {
    if !out.iter().any(|existing| *existing == url) {
        out.push(url);
    }
}

/// Return page image URLs in reading order.
///
/// With a selector, images are the selected `<img>` elements, or the images
/// inside selected containers. Without one, the tightest ancestor holding the
/// most page-like images wins (the reader container), which filters out
/// navigation thumbnails and banners.
pub fn find_images(
    html: &str,
    base: &str,
    selector: Option<&str>,
) -> Result<Vec<String>, ScanError> {
    let base_url = Url::parse(base).map_err(|_| ScanError::new("error.no_images"))?;
    let scanned = scan(html, &base_url);

    if let Some(selector) = selector.map(str::trim).filter(|value| !value.is_empty()) {
        let selectors = parse_selector_list(selector).map_err(|detail| {
            ScanError::with(
                "error.unexpected",
                vec![("error", format!("invalid CSS selector: {}", detail))],
            )
        })?;
        let mut urls = Vec::new();
        for candidate in &scanned {
            let ancestors: Vec<&Tag> = candidate.chain.iter().rev().map(|open| &open.tag).collect();
            if matches_any(&selectors, &candidate.tag, &ancestors) {
                push_unique(&mut urls, candidate.url.clone());
            }
        }
        return Ok(urls);
    }

    let pages: Vec<&Candidate> = scanned
        .iter()
        .filter(|candidate| looks_like_page(&candidate.tag, &candidate.url))
        .collect();
    if pages.is_empty() {
        return Ok(Vec::new());
    }

    // Count page-like images per ancestor. Each ancestor is identified by its
    // index on the stack; chains are root → parent, so a larger position means
    // a deeper element.
    let mut counts: Vec<(usize, usize, usize)> = Vec::new(); // (ancestor id, depth, count)
    for candidate in pages.iter() {
        for (depth, ancestor) in candidate.chain.iter().enumerate() {
            let key = Arc::as_ptr(ancestor) as usize;
            match counts.iter_mut().find(|(id, _, _)| *id == key) {
                Some(entry) => entry.2 += 1,
                None => counts.push((key, depth, 1)),
            }
        }
    }
    let best = counts
        .iter()
        .max_by(|a, b| a.2.cmp(&b.2).then(a.1.cmp(&b.1)))
        .map(|(id, _, _)| *id);

    let mut urls = Vec::new();
    match best {
        Some(best_id) => {
            for candidate in &pages {
                if candidate
                    .chain
                    .iter()
                    .any(|ancestor| Arc::as_ptr(ancestor) as usize == best_id)
                {
                    push_unique(&mut urls, candidate.url.clone());
                }
            }
        }
        None => {
            for candidate in &pages {
                push_unique(&mut urls, candidate.url.clone());
            }
        }
    }
    Ok(urls)
}

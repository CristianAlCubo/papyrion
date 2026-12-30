//! Shared helpers for export link resolution, asset naming, HTML escaping and
//! media classification.

use std::collections::HashMap;
use std::fs;

use papyrion_core::RelPath;
use papyrion_markdown::{parse_document_metadata, CatalogEntry, LinkCatalog};
use papyrion_storage::LocalStorageBackend;
use walkdir::WalkDir;

/// Escapes text for HTML text nodes and double-quoted attributes.
pub(crate) fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Reverses the escaping produced by the Markdown renderer (and common HTML
/// entities) for text that needs to be re-processed (e.g. syntax highlighting).
pub(crate) fn html_unescape_basic(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        let mut matched = false;
        while let Some(next) = chars.peek().copied() {
            if next == ';' {
                chars.next();
                matched = true;
                break;
            }
            if entity.len() > 12 || !(next.is_ascii_alphanumeric() || next == '#') {
                break;
            }
            entity.push(next);
            chars.next();
        }
        if matched {
            match entity.as_str() {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" | "#39" => out.push('\''),
                "nbsp" => out.push('\u{00a0}'),
                other => {
                    if let Some(num) = other
                        .strip_prefix("#x")
                        .or_else(|| other.strip_prefix("#X"))
                    {
                        if let Ok(code) = u32::from_str_radix(num, 16) {
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                                continue;
                            }
                        }
                    } else if let Some(num) = other.strip_prefix('#') {
                        if let Ok(code) = num.parse::<u32>() {
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                                continue;
                            }
                        }
                    }
                    out.push('&');
                    out.push_str(other);
                    out.push(';');
                }
            }
        } else {
            out.push('&');
            out.push_str(&entity);
        }
    }
    out
}

/// Percent-decodes a URL path.
pub(crate) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn normalize_rel(raw: &str) -> Option<String> {
    let replaced = raw.trim().replace('\\', "/");
    if replaced.is_empty() || replaced.starts_with('/') {
        return None;
    }
    let mut out: Vec<&str> = Vec::new();
    for segment in replaced.split('/') {
        match segment {
            "" | "." => continue,
            ".." => {
                out.pop()?;
            }
            other => out.push(other),
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out.join("/"))
    }
}

/// Resolves `target` relative to the parent directory of `source_doc`.
pub(crate) fn resolve_relative_to_doc(source_doc: &str, target: &str) -> Option<String> {
    let target = target.trim().replace('\\', "/");
    if target.is_empty() || target.starts_with('/') {
        return None;
    }
    let parent = source_doc
        .rsplit_once('/')
        .map(|(p, _)| p)
        .filter(|p| !p.is_empty());
    let joined = match parent {
        Some(parent) => format!("{parent}/{target}"),
        None => target,
    };
    normalize_rel(&joined)
}

/// Parses a `papyrion-asset://localhost/<projectId>/<encodedRelPath>` URL into
/// a project-relative path.
pub(crate) fn parse_papyrion_asset_url(target: &str) -> Option<String> {
    let rest = target
        .strip_prefix("papyrion-asset://localhost/")
        .or_else(|| target.strip_prefix("papyrion-asset://"))?;
    let rest = rest.trim_start_matches('/');
    let (_project_id, rel) = rest.split_once('/')?;
    let decoded = percent_decode(rel);
    normalize_rel(&decoded)
}

/// True for links that point outside the project / are not local file refs.
pub(crate) fn is_external_or_special(target: &str) -> bool {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('/') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
}

fn is_valid_local_file(store: &LocalStorageBackend, rel: &RelPath) -> bool {
    if rel.is_internal_papyrion() {
        return false;
    }
    match store.resolve_safe_path(rel) {
        Ok(path) => path.is_file(),
        Err(_) => false,
    }
}

/// Resolves a local asset reference from Markdown/HTML into a validated project
/// relative path. Returns `None` for external URLs, missing files, or paths that
/// escape the project root.
pub(crate) fn resolve_local_file(
    store: &LocalStorageBackend,
    source_doc: &RelPath,
    raw_target: &str,
) -> Option<RelPath> {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("papyrion-asset://") {
        let rel_str = parse_papyrion_asset_url(trimmed)?;
        let rel = RelPath::parse(&rel_str).ok()?;
        return is_valid_local_file(store, &rel).then_some(rel);
    }
    // Strip query/fragment for local file references.
    let without_fragment = trimmed.split_once('#').map(|(p, _)| p).unwrap_or(trimmed);
    let without_query = without_fragment
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(without_fragment);
    if is_external_or_special(without_query) {
        return None;
    }
    let decoded = percent_decode(without_query);
    // First try relative to the source document's directory.
    if let Some(rel_str) = resolve_relative_to_doc(source_doc.as_str(), &decoded) {
        if let Ok(rel) = RelPath::parse(&rel_str) {
            if is_valid_local_file(store, &rel) {
                return Some(rel);
            }
        }
    }
    // Fall back to a project-root relative path.
    if let Some(rel_str) = normalize_rel(&decoded) {
        if let Ok(rel) = RelPath::parse(&rel_str) {
            if is_valid_local_file(store, &rel) {
                return Some(rel);
            }
        }
    }
    None
}

/// Media classification by file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MediaKind {
    Image,
    Video,
    Audio,
    Board,
    Attachment,
}

pub(crate) fn classify_media(rel: &RelPath) -> MediaKind {
    match rel.extension().map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png") | Some("jpg") | Some("jpeg") | Some("gif") | Some("webp") | Some("svg")
        | Some("bmp") | Some("avif") | Some("ico") => MediaKind::Image,
        Some("mp4") | Some("webm") | Some("mov") | Some("mkv") | Some("avi") | Some("ogv")
        | Some("m4v") => MediaKind::Video,
        Some("mp3") | Some("wav") | Some("ogg") | Some("oga") | Some("flac") | Some("m4a")
        | Some("aac") => MediaKind::Audio,
        Some("excalidraw") => MediaKind::Board,
        _ => MediaKind::Attachment,
    }
}

pub(crate) fn mime_for(rel: &RelPath) -> String {
    mime_guess::from_path(rel.as_str())
        .first_or_octet_stream()
        .to_string()
}

pub(crate) fn sanitize_file_name(file_name: &str) -> String {
    let base = file_name
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("asset")
        .to_string();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '\0')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "asset".to_string()
    } else {
        trimmed.to_string()
    }
}

fn split_name_ext(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    }
}

/// Assigns collision-free filenames inside an exported `assets/` directory.
#[derive(Debug, Default)]
pub(crate) struct AssetNamer {
    by_source: HashMap<String, String>,
    used_by: HashMap<String, String>,
}

impl AssetNamer {
    pub fn bundled_name(&mut self, source_rel: &str) -> String {
        if let Some(existing) = self.by_source.get(source_rel) {
            return existing.clone();
        }
        let base = sanitize_file_name(source_rel.rsplit('/').next().unwrap_or(source_rel));
        let (stem, ext) = split_name_ext(&base);
        let mut candidate = base.clone();
        let mut counter = 1u32;
        while let Some(existing_source) = self.used_by.get(&candidate) {
            if existing_source == source_rel {
                self.by_source
                    .insert(source_rel.to_string(), candidate.clone());
                return candidate;
            }
            candidate = match ext {
                Some(ext) => format!("{stem}-{counter}.{ext}"),
                None => format!("{stem}-{counter}"),
            };
            counter += 1;
        }
        self.used_by
            .insert(candidate.clone(), source_rel.to_string());
        self.by_source
            .insert(source_rel.to_string(), candidate.clone());
        candidate
    }
}

/// Builds a link catalog of every public project file (Markdown metadata
/// included) for wikilink resolution.
pub(crate) fn build_link_catalog(store: &LocalStorageBackend) -> LinkCatalog {
    let root = store.root();
    let mut entries = Vec::new();
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.file_type().is_dir()
                && (name == ".papyrion" || name == ".git" || name == "node_modules"))
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel_raw) = entry.path().strip_prefix(root) else {
            continue;
        };
        let rel_str = rel_raw.to_string_lossy().replace('\\', "/");
        let Ok(rel) = RelPath::parse(&rel_str) else {
            continue;
        };
        let (doc_id, title) = if rel.is_markdown() {
            if let Ok(raw) = fs::read_to_string(entry.path()) {
                let (metadata, _) = parse_document_metadata(&raw);
                (metadata.id, metadata.title)
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        entries.push(CatalogEntry {
            path: rel_str,
            doc_id,
            title,
        });
    }
    LinkCatalog::new(entries)
}

/// Encodes bytes as a base64 data URL with the given MIME type.
pub(crate) fn data_uri(mime: &str, bytes: &[u8]) -> String {
    use base64::Engine as _;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime};base64,{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_protocol_paths() {
        assert_eq!(
            resolve_relative_to_doc("Notes/Guide.md", "../Assets/Images/a.png").as_deref(),
            Some("Assets/Images/a.png")
        );
        assert_eq!(
            resolve_relative_to_doc("Notes/Guide.md", "../../escape.md"),
            None
        );
        assert_eq!(
            parse_papyrion_asset_url("papyrion-asset://localhost/proj-1/Assets/Images/a%20b.png")
                .as_deref(),
            Some("Assets/Images/a b.png")
        );
    }

    #[test]
    fn asset_namer_deduplicates_collisions() {
        let mut namer = AssetNamer::default();
        assert_eq!(namer.bundled_name("Assets/Images/logo.png"), "logo.png");
        assert_eq!(namer.bundled_name("Other/logo.png"), "logo-1.png");
        assert_eq!(namer.bundled_name("Assets/Images/logo.png"), "logo.png");
    }
}

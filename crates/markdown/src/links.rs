//! Cross-project reference resolution and rename/move link rewriting.

use std::collections::HashMap;

use crate::parser::{markdown_link_regex, parse_wikilink_inner, scan_body, wikilink_regex};

#[derive(Clone, Debug, Default)]
pub struct CatalogEntry {
    pub path: String,
    pub doc_id: Option<String>,
    pub title: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct LinkCatalog {
    entries: Vec<CatalogEntry>,
    by_path: HashMap<String, usize>,
    by_path_lower: HashMap<String, usize>,
    by_id: HashMap<String, String>,
    by_stem: HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedLink {
    pub raw_text: String,
    pub target_path: Option<String>,
    pub target_id: Option<String>,
    pub heading: Option<String>,
    pub alias: Option<String>,
    pub line: usize,
    pub is_embed: bool,
    pub is_broken: bool,
    pub excerpt: String,
}

fn normalize_rel(path: &str) -> Option<String> {
    let replaced = path.trim().replace('\\', "/");
    if replaced.is_empty() {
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

fn resolve_relative(source_path: &str, target: &str) -> Option<String> {
    let target = target.trim().replace('\\', "/");
    if target.is_empty() {
        return None;
    }
    let parent = source_path
        .rsplit_once('/')
        .map(|(p, _)| p)
        .filter(|p| !p.is_empty());
    let joined = match parent {
        Some(parent) => format!("{parent}/{target}"),
        None => target,
    };
    normalize_rel(&joined)
}

fn strip_md_extension(path: &str) -> &str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".md") {
        &path[..path.len() - 3]
    } else if lower.ends_with(".markdown") {
        &path[..path.len() - 9]
    } else {
        path
    }
}

fn is_markdown_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn stem_of(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

/// Computes a POSIX relative path from `from_dir` (a project-relative folder,
/// possibly empty for project root) to `to_path` (project-relative file path).
/// Same-folder results are prefixed with `./`.
fn relative_path_from_dir(from_dir: &str, to_path: &str) -> String {
    let from: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let to: Vec<&str> = to_path.split('/').filter(|s| !s.is_empty()).collect();
    let mut common = 0usize;
    while common < from.len() && common < to.len() && from[common] == to[common] {
        common += 1;
    }
    let mut parts: Vec<&str> = Vec::new();
    parts.extend(std::iter::repeat_n("..", from.len() - common));
    for segment in &to[common..] {
        parts.push(segment);
    }
    if parts.is_empty() {
        return to_path.to_string();
    }
    let joined = parts.join("/");
    if !joined.starts_with("..") && !joined.contains('/') {
        format!("./{joined}")
    } else {
        joined
    }
}

fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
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

impl LinkCatalog {
    pub fn new(entries: Vec<CatalogEntry>) -> Self {
        let mut catalog = LinkCatalog::default();
        for entry in entries {
            let path = normalize_rel(&entry.path).unwrap_or_else(|| entry.path.clone());
            let idx = catalog.entries.len();
            let mut normalized_entry = entry;
            normalized_entry.path = path.clone();
            if let Some(doc_id) = normalized_entry.doc_id.clone() {
                catalog
                    .by_id
                    .entry(doc_id.trim().to_ascii_lowercase())
                    .or_insert_with(|| path.clone());
            }
            catalog.by_path.entry(path.clone()).or_insert(idx);
            catalog
                .by_path_lower
                .entry(path.to_ascii_lowercase())
                .or_insert(idx);
            let stem = stem_of(&path).to_ascii_lowercase();
            let stem_entries = catalog.by_stem.entry(stem).or_default();
            if !stem_entries.iter().any(|p| p == &path) {
                stem_entries.push(path);
            }
            catalog.entries.push(normalized_entry);
        }
        catalog
    }

    fn entry_path(&self, idx: usize) -> String {
        self.entries[idx].path.clone()
    }

    fn lookup_exact_or_md(&self, path: &str) -> Option<String> {
        if let Some(idx) = self.by_path.get(path) {
            return Some(self.entry_path(*idx));
        }
        if !is_markdown_path(path) {
            let with_md = format!("{path}.md");
            if let Some(idx) = self.by_path.get(&with_md) {
                return Some(self.entry_path(*idx));
            }
        }
        None
    }

    fn lookup_case_insensitive(&self, path: &str) -> Option<String> {
        let lower = path.to_ascii_lowercase();
        if let Some(idx) = self.by_path_lower.get(&lower) {
            return Some(self.entry_path(*idx));
        }
        if !is_markdown_path(path) {
            let lower_md = format!("{lower}.md");
            if let Some(idx) = self.by_path_lower.get(&lower_md) {
                return Some(self.entry_path(*idx));
            }
        }
        None
    }

    /// Resolves an internal link target (path, name, or `id:UUID`) relative to
    /// the source document, returning the canonical catalog path if found.
    pub fn resolve(&self, target: &str, source_path: &str) -> Option<String> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(id) = trimmed.strip_prefix("id:") {
            return self.resolve_by_id(id);
        }
        let decoded = percent_decode_path(trimmed);
        let target = decoded.as_str();

        // 1. Exact normalized project-relative path (with or without `.md`).
        if let Some(normalized) = normalize_rel(target) {
            if let Some(found) = self.lookup_exact_or_md(&normalized) {
                return Some(found);
            }
        }

        // 2. Relative to the source document's parent folder.
        if let Some(relative) = resolve_relative(source_path, target) {
            if let Some(found) = self.lookup_exact_or_md(&relative) {
                return Some(found);
            }
        }

        // 3. Case-insensitive exact path fallback.
        if let Some(normalized) = normalize_rel(target) {
            if let Some(found) = self.lookup_case_insensitive(&normalized) {
                return Some(found);
            }
        }
        if let Some(relative) = resolve_relative(source_path, target) {
            if let Some(found) = self.lookup_case_insensitive(&relative) {
                return Some(found);
            }
        }

        // 4. Unique filename stem match (case-insensitive).
        let target_norm = normalize_rel(target)?;
        let last = target_norm.rsplit('/').next().unwrap_or(&target_norm);
        let stem = stem_of(last).to_ascii_lowercase();
        if let Some(matches) = self.by_stem.get(&stem) {
            if matches.len() == 1 {
                return matches.first().cloned();
            }
        }
        None
    }

    /// Resolves a stable frontmatter document ID to its project-relative path.
    pub fn resolve_by_id(&self, doc_id: &str) -> Option<String> {
        let key = doc_id.trim().strip_prefix("id:").unwrap_or(doc_id.trim());
        self.by_id.get(&key.to_ascii_lowercase()).cloned()
    }

    /// Returns the catalog title for a path, if one was provided.
    pub fn title_for(&self, path: &str) -> Option<String> {
        let normalized = normalize_rel(path).unwrap_or_else(|| path.to_string());
        let idx = self
            .by_path
            .get(&normalized)
            .or_else(|| self.by_path_lower.get(&normalized.to_ascii_lowercase()))?;
        self.entries.get(*idx).and_then(|e| e.title.clone())
    }
}

/// Extracts links from a document and resolves them against the catalog.
pub fn extract_and_resolve_links(
    raw_md: &str,
    source_path: &str,
    catalog: &LinkCatalog,
) -> Vec<ResolvedLink> {
    crate::parser::extract_links(raw_md)
        .into_iter()
        .map(|link| {
            let (target_path, target_id, is_broken) =
                if let Some(id) = link.target.strip_prefix("id:") {
                    let id = id.trim().to_string();
                    let resolved = catalog.resolve_by_id(&id);
                    let broken = resolved.is_none();
                    (resolved, Some(id), broken)
                } else {
                    let resolved = catalog.resolve(&link.target, source_path);
                    let broken = resolved.is_none();
                    (resolved, None, broken)
                };
            ResolvedLink {
                raw_text: link.raw_text,
                target_path,
                target_id,
                heading: link.heading,
                alias: link.alias,
                line: link.line,
                is_embed: link.is_embed,
                is_broken,
                excerpt: link.excerpt,
            }
        })
        .collect()
}

fn normalize_compare_path(path: &str) -> Option<String> {
    normalize_rel(path)
}

fn path_matches_old(candidate: &str, old_target_path: &str) -> bool {
    let Some(candidate_norm) = normalize_compare_path(candidate) else {
        return false;
    };
    let Some(old_norm) = normalize_compare_path(old_target_path) else {
        return false;
    };
    if candidate_norm.eq_ignore_ascii_case(&old_norm) {
        return true;
    }
    strip_md_extension(&candidate_norm).eq_ignore_ascii_case(strip_md_extension(&old_norm))
}

fn wikilink_target_matches(target: &str, source_path: &str, old_target_path: &str) -> bool {
    let Some(old_norm) = normalize_rel(old_target_path) else {
        return false;
    };
    if let Some(norm) = normalize_rel(target) {
        if path_matches_old(&norm, &old_norm) {
            return true;
        }
    }
    if let Some(relative) = resolve_relative(source_path, target) {
        if path_matches_old(&relative, &old_norm) {
            return true;
        }
    }
    // Bare note-name wikilinks (e.g. `[[Old]]`) match by filename stem.
    if !target.contains('/') {
        let target_stem = stem_of(target);
        let old_stem = stem_of(&old_norm);
        if target_stem.eq_ignore_ascii_case(old_stem) {
            return true;
        }
    }
    false
}

fn wikilink_target_text(new_target_path: &str) -> String {
    let normalized = normalize_rel(new_target_path).unwrap_or_else(|| new_target_path.to_string());
    if is_markdown_path(&normalized) {
        strip_md_extension(&normalized).to_string()
    } else {
        normalized
    }
}

fn apply_replacements(raw: &str, mut replacements: Vec<(usize, usize, String)>) -> (String, bool) {
    if replacements.is_empty() {
        return (raw.to_string(), false);
    }
    replacements.sort_by_key(|(start, _, _)| *start);
    let mut output = String::with_capacity(raw.len() + 32);
    let mut cursor = 0usize;
    let mut changed = false;
    for (start, end, replacement) in replacements {
        if start < cursor || end > raw.len() || start > end {
            continue;
        }
        let original = &raw[start..end];
        if original == replacement {
            continue;
        }
        output.push_str(&raw[cursor..start]);
        output.push_str(&replacement);
        cursor = end;
        changed = true;
    }
    if !changed {
        return (raw.to_string(), false);
    }
    output.push_str(&raw[cursor..]);
    (output, true)
}

struct MarkdownDest<'a> {
    path: &'a str,
    fragment: Option<&'a str>,
    suffix: &'a str,
    angle: bool,
}

fn parse_markdown_dest_inside(inside: &str) -> Option<MarkdownDest<'_>> {
    let trimmed = inside.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (dest, suffix, angle) = if let Some(rest) = trimmed.strip_prefix('<') {
        let close = rest.find('>')?;
        (&rest[..close], &rest[close + 1..], true)
    } else {
        let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
        (&trimmed[..end], &trimmed[end..], false)
    };
    let (path, fragment) = match dest.split_once('#') {
        Some((p, f)) => (p, Some(f)),
        None => (dest, None),
    };
    Some(MarkdownDest {
        path,
        fragment,
        suffix,
        angle,
    })
}

fn format_markdown_dest(
    new_path: &str,
    fragment: Option<&str>,
    suffix: &str,
    angle: bool,
) -> String {
    let mut dest = new_path.to_string();
    if let Some(fragment) = fragment {
        dest.push('#');
        dest.push_str(fragment);
    }
    if angle || dest.contains(char::is_whitespace) {
        format!("<{dest}>{suffix}")
    } else {
        format!("{dest}{suffix}")
    }
}

/// Rewrites references to `old_target_path` so they point at `new_target_path`
/// after a rename or move. Wikilinks preserve heading anchors and aliases and
/// `[[id:...]]` links are left untouched. Code blocks and inline code are
/// never modified.
pub fn rewrite_links_on_move(
    source_doc_path: &str,
    source_raw_md: &str,
    old_target_path: &str,
    new_target_path: &str,
    _target_doc_id: Option<&str>,
) -> (String, bool) {
    let scanned = scan_body(source_raw_md);
    let masked = &scanned.masked;
    let source_norm = normalize_rel(source_doc_path).unwrap_or_else(|| source_doc_path.to_string());
    let source_dir = parent_dir(&source_norm);
    let new_norm = normalize_rel(new_target_path).unwrap_or_else(|| new_target_path.to_string());
    let old_norm = normalize_rel(old_target_path).unwrap_or_else(|| old_target_path.to_string());

    let mut replacements: Vec<(usize, usize, String)> = Vec::new();

    for caps in wikilink_regex().captures_iter(masked) {
        let (Some(full), Some(inner)) = (caps.get(0), caps.get(2)) else {
            continue;
        };
        let (target, heading, alias) = parse_wikilink_inner(inner.as_str());
        if target.is_empty() || target.starts_with("id:") {
            continue;
        }
        if !wikilink_target_matches(&target, source_doc_path, old_target_path) {
            continue;
        }
        let bang = if caps.get(1).map(|m| m.as_str()) == Some("!") {
            "!"
        } else {
            ""
        };
        let same_folder = parent_dir(&old_norm).eq_ignore_ascii_case(parent_dir(&new_norm));
        let new_wikilink_target = if !target.contains('/') && same_folder {
            let file = new_norm.rsplit('/').next().unwrap_or(&new_norm);
            if is_markdown_path(&new_norm) {
                strip_md_extension(file).to_string()
            } else {
                file.to_string()
            }
        } else {
            wikilink_target_text(&new_norm)
        };
        let mut rebuilt = String::from(bang);
        rebuilt.push_str("[[");
        rebuilt.push_str(&new_wikilink_target);
        if let Some(heading) = &heading {
            rebuilt.push('#');
            rebuilt.push_str(heading);
        }
        if let Some(alias) = &alias {
            rebuilt.push('|');
            rebuilt.push_str(alias);
        }
        rebuilt.push_str("]]");
        let abs_start = scanned.body_offset + full.start();
        let abs_end = scanned.body_offset + full.end();
        replacements.push((abs_start, abs_end, rebuilt));
    }

    for caps in markdown_link_regex().captures_iter(masked) {
        let (Some(full), Some(inside)) = (caps.get(0), caps.get(3)) else {
            continue;
        };
        let Some(dest) = parse_markdown_dest_inside(inside.as_str()) else {
            continue;
        };
        if dest.path.is_empty()
            || dest.path.contains("://")
            || dest.path.starts_with("mailto:")
            || dest.path.starts_with("tel:")
            || dest.path.starts_with("data:")
            || dest.path.starts_with('#')
        {
            continue;
        }
        let points_at_old = {
            let direct = normalize_rel(dest.path)
                .map(|p| path_matches_old(&p, old_target_path))
                .unwrap_or(false);
            let relative = resolve_relative(source_doc_path, dest.path)
                .map(|p| path_matches_old(&p, old_target_path))
                .unwrap_or(false);
            direct || relative
        };
        if !points_at_old {
            continue;
        }

        let mut new_rel = relative_path_from_dir(source_dir, &new_norm);
        let original_had_md = is_markdown_path(dest.path);
        if !original_had_md && is_markdown_path(&new_rel) {
            new_rel = strip_md_extension(&new_rel).to_string();
        }
        if dest.path.starts_with("./") && !new_rel.starts_with("./") && !new_rel.starts_with("..") {
            new_rel = format!("./{new_rel}");
        }
        let new_inside = format_markdown_dest(&new_rel, dest.fragment, dest.suffix, dest.angle);
        let abs_start = scanned.body_offset + inside.start();
        let abs_end = scanned.body_offset + inside.end();
        let _ = full;
        replacements.push((abs_start, abs_end, new_inside));
    }

    apply_replacements(source_raw_md, replacements)
}

fn wikilink_display_text(target: &str, resolved_path: &str, catalog: &LinkCatalog) -> String {
    if target.starts_with("id:") {
        if let Some(title) = catalog.title_for(resolved_path) {
            if !title.trim().is_empty() {
                return title;
            }
        }
    }
    let last = target.rsplit('/').next().unwrap_or(target);
    if is_markdown_path(resolved_path) || !last.contains('.') {
        stem_of(last).to_string()
    } else {
        last.to_string()
    }
}

/// Converts resolvable `[[wikilinks]]` and `![[embeds]]` into standard
/// relative Markdown links/images suitable for portable export. Unresolvable
/// links are left untouched.
pub fn convert_wikilinks_to_relative_links(
    raw_md: &str,
    source_path: &str,
    catalog: &LinkCatalog,
) -> (String, bool) {
    let scanned = scan_body(raw_md);
    let masked = &scanned.masked;
    let source_norm = normalize_rel(source_path).unwrap_or_else(|| source_path.to_string());
    let source_dir = parent_dir(&source_norm);

    let mut replacements: Vec<(usize, usize, String)> = Vec::new();

    for caps in wikilink_regex().captures_iter(masked) {
        let (Some(full), Some(inner)) = (caps.get(0), caps.get(2)) else {
            continue;
        };
        let (target, heading, alias) = parse_wikilink_inner(inner.as_str());
        if target.is_empty() {
            continue;
        }
        let resolved = if let Some(id) = target.strip_prefix("id:") {
            catalog.resolve_by_id(id)
        } else {
            catalog.resolve(&target, source_path)
        };
        let Some(resolved_path) = resolved else {
            continue;
        };
        let relative = relative_path_from_dir(source_dir, &resolved_path);
        let display =
            alias.unwrap_or_else(|| wikilink_display_text(&target, &resolved_path, catalog));
        let display = display.replace('[', "\\[").replace(']', "\\]");
        let bang = if caps.get(1).map(|m| m.as_str()) == Some("!") {
            "!"
        } else {
            ""
        };
        let mut link = String::from(bang);
        link.push('[');
        link.push_str(&display);
        link.push_str("](");
        let mut dest = relative;
        if let Some(heading) = heading {
            dest.push('#');
            dest.push_str(&heading);
        }
        if dest.contains(char::is_whitespace) {
            link.push('<');
            link.push_str(&dest);
            link.push('>');
        } else {
            link.push_str(&dest);
        }
        link.push(')');
        let abs_start = scanned.body_offset + full.start();
        let abs_end = scanned.body_offset + full.end();
        replacements.push((abs_start, abs_end, link));
    }

    apply_replacements(raw_md, replacements)
}

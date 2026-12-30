//! Markdown extraction utilities: headings, plain searchable text, wikilinks,
//! embeds, relative links, and LaTeX math spans.
//!
//! Link extraction deliberately ignores fenced code blocks and inline code
//! spans, so examples inside documentation are never treated as live links.

use std::sync::LazyLock;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use regex::Regex;

use crate::frontmatter::split_frontmatter;

static WIKILINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(!?)\[\[([^\[\]\n]+)\]\]").unwrap_or_else(|_| unreachable!("static regex"))
});
static MD_LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(!?)\[([^\[\]\n]*)\]\(([^)\n]+)\)")
        .unwrap_or_else(|_| unreachable!("static regex"))
});
static DISPLAY_MATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\$\$(.+?)\$\$").unwrap_or_else(|_| unreachable!("static regex"))
});
static INLINE_MATH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\$([^$\n]+?)\$").unwrap_or_else(|_| unreachable!("static regex"))
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedLink {
    pub raw_text: String,
    pub target: String,
    pub heading: Option<String>,
    pub alias: Option<String>,
    pub line: usize,
    pub is_embed: bool,
    pub is_wikilink: bool,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathSpan {
    pub content: String,
    pub line: usize,
    pub display: bool,
}

/// A body slice whose code regions are masked out while preserving byte
/// offsets and newlines.
pub(crate) struct ScannedBody<'a> {
    pub body: &'a str,
    pub body_offset: usize,
    pub line_offset: usize,
    pub masked: String,
}

pub(crate) fn wikilink_regex() -> &'static Regex {
    &WIKILINK_RE
}

pub(crate) fn markdown_link_regex() -> &'static Regex {
    &MD_LINK_RE
}

/// Parses the inside of `[[...]]` into `(target, heading, alias)`.
pub(crate) fn parse_wikilink_inner(inner: &str) -> (String, Option<String>, Option<String>) {
    let (left, alias) = match inner.split_once('|') {
        Some((l, a)) => {
            let alias = a.trim();
            (
                l,
                if alias.is_empty() {
                    None
                } else {
                    Some(alias.to_string())
                },
            )
        }
        None => (inner, None),
    };
    let (target_part, heading) = match left.split_once('#') {
        Some((t, h)) => {
            let heading = h.trim();
            (
                t,
                if heading.is_empty() {
                    None
                } else {
                    Some(heading.to_string())
                },
            )
        }
        None => (left, None),
    };
    (target_part.trim().to_string(), heading, alias)
}

fn mask_range(bytes: &mut [u8], start: usize, end: usize) {
    for byte in &mut bytes[start..end] {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }
}

fn parse_fence_line(line_no_cr: &str) -> Option<(u8, usize)> {
    let leading = line_no_cr.bytes().take_while(|b| *b == b' ').count();
    if leading > 3 {
        return None;
    }
    let rest = &line_no_cr[leading..];
    let first = *rest.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let count = rest.bytes().take_while(|b| *b == first).count();
    if count < 3 {
        return None;
    }
    // According to CommonMark, backtick fences cannot contain backticks in the
    // info string; this also avoids interpreting inline code like ```foo``` as
    // a fence when followed by more backticks on the same line.
    let info = &rest[count..];
    if first == b'`' && info.contains('`') {
        return None;
    }
    Some((first, count))
}

fn is_closing_fence(line_no_cr: &str, fence_char: u8, fence_len: usize) -> bool {
    let leading = line_no_cr.bytes().take_while(|b| *b == b' ').count();
    if leading > 3 {
        return false;
    }
    let rest = &line_no_cr[leading..];
    let count = rest.bytes().take_while(|b| *b == fence_char).count();
    count >= fence_len && rest[count..].trim().is_empty()
}

fn mask_fenced_code_blocks(body: &str) -> Vec<u8> {
    let mut bytes = body.as_bytes().to_vec();
    let mut open_fence: Option<(u8, usize)> = None;
    let mut offset = 0usize;

    for line in body.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let line_end = line_start + line.strip_suffix('\n').unwrap_or(line).len();
        let content = line.strip_suffix('\n').unwrap_or(line);
        let no_cr = content.strip_suffix('\r').unwrap_or(content);

        if let Some((fence_char, fence_len)) = open_fence {
            mask_range(&mut bytes, line_start, line_end);
            if is_closing_fence(no_cr, fence_char, fence_len) {
                open_fence = None;
            }
        } else if let Some((fence_char, fence_len)) = parse_fence_line(no_cr) {
            mask_range(&mut bytes, line_start, line_end);
            open_fence = Some((fence_char, fence_len));
        }
    }

    bytes
}

fn mask_inline_code(bytes: &mut [u8]) {
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        if bytes[i] != b'`' {
            i += 1;
            continue;
        }
        let run_len = bytes[i..].iter().take_while(|b| **b == b'`').count();
        let mut k = i + run_len;
        let mut close: Option<usize> = None;
        while k < len {
            if bytes[k] == b'`' {
                let n = bytes[k..].iter().take_while(|b| **b == b'`').count();
                if n == run_len {
                    close = Some(k + n);
                    break;
                }
                k += n;
            } else {
                k += 1;
            }
        }
        if let Some(end) = close {
            mask_range(bytes, i, end);
            i = end;
        } else {
            i += run_len;
        }
    }
}

/// Produces the body after frontmatter with fenced code blocks and inline code
/// spans blanked to spaces while keeping byte offsets and newlines intact.
pub(crate) fn scan_body(raw: &str) -> ScannedBody<'_> {
    let split = split_frontmatter(raw);
    let body = split.body;
    let body_offset = raw.len() - body.len();
    let line_offset = raw[..body_offset].bytes().filter(|b| *b == b'\n').count();
    let mut bytes = mask_fenced_code_blocks(body);
    mask_inline_code(&mut bytes);
    // SAFETY: masking only replaces non-newline bytes with ASCII spaces, so the
    // resulting bytes are always valid UTF-8 with the exact same length.
    let masked = String::from_utf8(bytes).unwrap_or_default();
    ScannedBody {
        body,
        body_offset,
        line_offset,
        masked,
    }
}

fn line_number_at(text: &str, byte_offset: usize) -> usize {
    let end = byte_offset.min(text.len());
    text[..end].bytes().filter(|b| *b == b'\n').count() + 1
}

fn excerpt_for_offset(body: &str, start: usize, end: usize) -> String {
    let start = start.min(body.len());
    let end = end.min(body.len());
    let line_start = body[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = body[end..]
        .find('\n')
        .map(|i| end + i)
        .unwrap_or(body.len());
    let line = body.get(line_start..line_end).unwrap_or("").trim();
    line.chars().take(160).collect()
}

fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH
}

fn heading_level_value(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// Extracts ATX and Setext headings from a Markdown document (ignoring
/// frontmatter). Line numbers are 1-based within the original document.
pub fn extract_headings(raw_md: &str) -> Vec<Heading> {
    let split = split_frontmatter(raw_md);
    let body = split.body;
    let body_offset = raw_md.len() - body.len();
    let line_offset = raw_md[..body_offset]
        .bytes()
        .filter(|b| *b == b'\n')
        .count();

    let mut headings = Vec::new();
    let mut current: Option<(u8, usize, String)> = None;

    for (event, range) in Parser::new_ext(body, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let line = line_offset + line_number_at(body, range.start);
                current = Some((heading_level_value(level), line, String::new()));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, line, raw_text)) = current.take() {
                    let text = raw_text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !text.is_empty() {
                        headings.push(Heading { level, text, line });
                    }
                }
            }
            Event::Text(text) | Event::Code(text) | Event::InlineMath(text)
                if current.is_some() =>
            {
                if let Some((_, _, buf)) = current.as_mut() {
                    buf.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak if current.is_some() => {
                if let Some((_, _, buf)) = current.as_mut() {
                    buf.push(' ');
                }
            }
            _ => {}
        }
    }

    headings
}

/// Extracts plain searchable text from Markdown, stripping frontmatter, code
/// fences, and Markdown syntax, and collapsing whitespace.
pub fn extract_plain_text(raw_md: &str) -> String {
    let split = split_frontmatter(raw_md);
    let mut pieces: Vec<String> = Vec::new();
    let mut current = String::new();

    let flush = |current: &mut String, pieces: &mut Vec<String>| {
        let trimmed = current.trim();
        if !trimmed.is_empty() {
            pieces.push(trimmed.to_string());
        }
        current.clear();
    };

    for event in Parser::new_ext(split.body, options()) {
        match event {
            Event::Text(text)
            | Event::Code(text)
            | Event::InlineMath(text)
            | Event::DisplayMath(text) => current.push_str(&text),
            Event::SoftBreak | Event::HardBreak => current.push(' '),
            Event::Start(Tag::Paragraph)
            | Event::Start(Tag::Heading { .. })
            | Event::Start(Tag::Item)
            | Event::Start(Tag::CodeBlock(_))
            | Event::Start(Tag::BlockQuote(_))
            | Event::Start(Tag::FootnoteDefinition(_)) => flush(&mut current, &mut pieces),
            Event::End(TagEnd::Paragraph)
            | Event::End(TagEnd::Heading(_))
            | Event::End(TagEnd::Item)
            | Event::End(TagEnd::CodeBlock)
            | Event::End(TagEnd::BlockQuote(_))
            | Event::End(TagEnd::FootnoteDefinition) => flush(&mut current, &mut pieces),
            Event::Start(Tag::TableCell) | Event::End(TagEnd::TableCell) => current.push(' '),
            _ => {}
        }
    }
    flush(&mut current, &mut pieces);
    pieces.join(" ")
}

fn parse_markdown_destination(raw_inside: &str) -> Option<String> {
    let trimmed = raw_inside.trim();
    if trimmed.is_empty() {
        return None;
    }
    let dest = if let Some(rest) = trimmed.strip_prefix('<') {
        let close = rest.find('>')?;
        &rest[..close]
    } else {
        trimmed
            .split_once(char::is_whitespace)
            .map(|(d, _)| d)
            .unwrap_or(trimmed)
    };
    let dest = dest.trim();
    if dest.is_empty() {
        return None;
    }
    if dest.contains("://")
        || dest.starts_with("mailto:")
        || dest.starts_with("tel:")
        || dest.starts_with("data:")
        || dest.starts_with('#')
    {
        return None;
    }
    Some(dest.to_string())
}

/// Extracts wikilinks, embeds, and standard relative Markdown links/images
/// while skipping fenced code blocks and inline code spans.
pub fn extract_links(raw_md: &str) -> Vec<ExtractedLink> {
    let scanned = scan_body(raw_md);
    let body = scanned.body;
    let masked = &scanned.masked;

    let mut found: Vec<(usize, ExtractedLink)> = Vec::new();

    for caps in WIKILINK_RE.captures_iter(masked) {
        let Some(full) = caps.get(0) else { continue };
        let Some(inner) = caps.get(2) else { continue };
        let (target, heading, alias) = parse_wikilink_inner(inner.as_str());
        if target.is_empty() {
            continue;
        }
        let is_embed = caps.get(1).map(|m| m.as_str()) == Some("!");
        let raw_text = body
            .get(full.start()..full.end())
            .unwrap_or(inner.as_str())
            .to_string();
        let line = scanned.line_offset + line_number_at(masked, full.start());
        let excerpt = excerpt_for_offset(body, full.start(), full.end());
        found.push((
            full.start(),
            ExtractedLink {
                raw_text,
                target,
                heading,
                alias,
                line,
                is_embed,
                is_wikilink: true,
                excerpt,
            },
        ));
    }

    for caps in MD_LINK_RE.captures_iter(masked) {
        let Some(full) = caps.get(0) else { continue };
        let Some(inside) = caps.get(3) else { continue };
        let Some(dest) = parse_markdown_destination(inside.as_str()) else {
            continue;
        };
        let (target, heading) = match dest.split_once('#') {
            Some((t, h)) => {
                let h = h.trim();
                (
                    t.to_string(),
                    if h.is_empty() {
                        None
                    } else {
                        Some(h.to_string())
                    },
                )
            }
            None => (dest, None),
        };
        if target.trim().is_empty() {
            continue;
        }
        let is_embed = caps.get(1).map(|m| m.as_str()) == Some("!");
        let raw_text = body
            .get(full.start()..full.end())
            .unwrap_or(full.as_str())
            .to_string();
        let line = scanned.line_offset + line_number_at(masked, full.start());
        let excerpt = excerpt_for_offset(body, full.start(), full.end());
        found.push((
            full.start(),
            ExtractedLink {
                raw_text,
                target: target.trim().to_string(),
                heading,
                alias: None,
                line,
                is_embed,
                is_wikilink: false,
                excerpt,
            },
        ));
    }

    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, link)| link).collect()
}

/// Extracts inline (`$...$`) and display (`$$...$$`) LaTeX math spans while
/// ignoring code blocks and inline code.
pub fn extract_math(raw_md: &str) -> Vec<MathSpan> {
    let scanned = scan_body(raw_md);
    let masked = &scanned.masked;
    let mut spans: Vec<(usize, MathSpan)> = Vec::new();
    let mut occupied: Vec<(usize, usize)> = Vec::new();

    for caps in DISPLAY_MATH_RE.captures_iter(masked) {
        let (Some(full), Some(inner)) = (caps.get(0), caps.get(1)) else {
            continue;
        };
        occupied.push((full.start(), full.end()));
        spans.push((
            full.start(),
            MathSpan {
                content: inner.as_str().to_string(),
                line: scanned.line_offset + line_number_at(masked, full.start()),
                display: true,
            },
        ));
    }

    for caps in INLINE_MATH_RE.captures_iter(masked) {
        let (Some(full), Some(inner)) = (caps.get(0), caps.get(1)) else {
            continue;
        };
        if occupied
            .iter()
            .any(|(s, e)| full.start() >= *s && full.end() <= *e)
        {
            continue;
        }
        spans.push((
            full.start(),
            MathSpan {
                content: inner.as_str().to_string(),
                line: scanned.line_offset + line_number_at(masked, full.start()),
                display: false,
            },
        ));
    }

    spans.sort_by_key(|(start, _)| *start);
    spans.into_iter().map(|(_, span)| span).collect()
}

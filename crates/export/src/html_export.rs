//! Editorial Light Paper HTML5 export generator.
//!
//! Produces a self-contained or asset-linked HTML document with metadata
//! header, optional TOC, Syntect syntax highlighting, offline KaTeX math,
//! inline Excalidraw SVG snapshots, local media embedding/reference cards,
//! ammonia-sanitized Markdown HTML, and zero external runtime dependencies.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use papyrion_core::{
    DomainError, ExportFormat, ExportRequest, ExportResult, PdfLayoutOptions, RelPath,
};
use papyrion_markdown::{convert_wikilinks_to_relative_links, render_markdown_html};
use papyrion_storage::{atomic_write_bytes, LocalStorageBackend};
use regex::Regex;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::SyntaxSet;

use crate::excalidraw_svg::render_excalidraw_svg;
use crate::util::{
    build_link_catalog, classify_media, data_uri, html_escape, html_unescape_basic,
    is_external_or_special, mime_for, resolve_local_file, AssetNamer, MediaKind,
};

const KATEX_OFFLINE_CSS: &str = include_str!("../assets/katex/katex.offline.css");
const KATEX_JS: &str = include_str!("../assets/katex/katex.min.js");
const KATEX_AUTO_RENDER_JS: &str = include_str!("../assets/katex/auto-render.min.js");
const SELF_CONTAINED_MEDIA_LIMIT: usize = 5 * 1024 * 1024;

fn static_regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|_| unreachable!("static regex"))
}

struct Highlighting {
    syntax_set: SyntaxSet,
    theme: Theme,
}

static HIGHLIGHTING: LazyLock<Highlighting> = LazyLock::new(|| {
    let syntax_set = SyntaxSet::load_defaults_newlines();
    let theme_set = ThemeSet::load_defaults();
    let theme = theme_set
        .themes
        .get("InspiredGitHub")
        .or_else(|| theme_set.themes.values().next())
        .cloned()
        .unwrap_or_default();
    Highlighting { syntax_set, theme }
});

/// Options controlling HTML generation.
#[derive(Debug, Clone, Default)]
pub struct HtmlBuildOptions {
    /// Inline CSS/JS/fonts and base64 media into a single HTML file.
    pub self_contained: bool,
    pub include_toc: bool,
    /// Print/PDF mode: static media reference cards + `@page` rules.
    pub print_mode: bool,
    pub pdf_layout: Option<PdfLayoutOptions>,
}

impl HtmlBuildOptions {
    pub fn web(self_contained: bool, include_toc: bool) -> Self {
        Self {
            self_contained,
            include_toc,
            print_mode: false,
            pdf_layout: None,
        }
    }

    pub fn print(layout: PdfLayoutOptions) -> Self {
        Self {
            self_contained: true,
            include_toc: false,
            print_mode: true,
            pdf_layout: Some(layout),
        }
    }
}

/// Result of building an HTML document.
#[derive(Debug, Clone)]
pub struct BuiltHtmlDocument {
    pub html: String,
    pub warnings: Vec<String>,
    pub assets_copied_bytes: u64,
}

fn protect_code_language_classes(html: &str) -> String {
    let re = static_regex(r#"class="language-([^"]*)""#);
    re.replace_all(html, r#"data-papyrion-lang="$1""#)
        .into_owned()
}

fn restore_code_language_classes(html: &str) -> String {
    let re = static_regex(r#"data-papyrion-lang="([^"]*)""#);
    re.replace_all(html, r#"class="language-$1""#).into_owned()
}

/// Sanitizes Markdown-rendered HTML via ammonia while preserving the classes
/// and attributes emitted by the trusted Markdown renderer.
fn sanitize_markdown_fragment(html: &str) -> String {
    let protected = protect_code_language_classes(html);
    let mut builder = ammonia::Builder::default();
    builder
        .add_tags(&["input", "dt", "main", "section"])
        .add_generic_attributes(&["id", "style", "data-papyrion-lang"])
        .add_tag_attributes("input", &["type", "disabled", "checked"])
        .add_tag_attributes("ol", &["start"])
        .add_tag_attributes("a", &["target"])
        .add_tag_attributes("img", &["src", "alt", "title"])
        .add_allowed_classes("span", &["papyrion-math-inline"])
        .add_allowed_classes("div", &["papyrion-math-block", "footnote"])
        .strip_comments(true)
        .link_rel(Some("noopener noreferrer"));
    let cleaned = builder.clean(&protected).to_string();
    restore_code_language_classes(&cleaned)
}

fn sanitize_language_token(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '_' | '-' | '.'))
        .take(40)
        .collect()
}

fn escape_code_text(input: &str) -> String {
    html_escape(input)
}

fn highlight_code_to_html(language: Option<&str>, code: &str) -> String {
    let sanitized_lang = language.map(sanitize_language_token);
    let class_attr = match sanitized_lang.as_deref() {
        Some(lang) if !lang.is_empty() => {
            format!(" class=\"language-{}\"", html_escape(lang))
        }
        _ => String::new(),
    };
    let pre_lang_attr = match sanitized_lang.as_deref() {
        Some(lang) if !lang.is_empty() => format!(" data-language=\"{}\"", html_escape(lang)),
        _ => String::new(),
    };

    let highlighting = &*HIGHLIGHTING;
    let syntax = language
        .and_then(|lang| highlighting.syntax_set.find_syntax_by_token(lang))
        .unwrap_or_else(|| highlighting.syntax_set.find_syntax_plain_text());
    let mut highlighter = HighlightLines::new(syntax, &highlighting.theme);
    let mut body = String::new();
    let mut failed = false;
    for line in code.split_inclusive('\n') {
        match highlighter.highlight_line(line, &highlighting.syntax_set) {
            Ok(regions) => {
                for (style, text) in regions {
                    let escaped = escape_code_text(text);
                    if escaped.is_empty() {
                        continue;
                    }
                    let fg = style.foreground;
                    let mut css = format!("color:#{:02x}{:02x}{:02x}", fg.r, fg.g, fg.b);
                    if style
                        .font_style
                        .contains(syntect::highlighting::FontStyle::BOLD)
                    {
                        css.push_str(";font-weight:600");
                    }
                    if style
                        .font_style
                        .contains(syntect::highlighting::FontStyle::ITALIC)
                    {
                        css.push_str(";font-style:italic");
                    }
                    body.push_str(&format!("<span style=\"{css}\">{escaped}</span>"));
                }
            }
            Err(_) => {
                failed = true;
                body.push_str(&escape_code_text(line));
            }
        }
    }
    if failed && body.is_empty() {
        body = escape_code_text(code);
    }
    format!("<pre class=\"code-block\"{pre_lang_attr}><code{class_attr}>{body}</code></pre>")
}

fn highlight_code_blocks(html: &str) -> String {
    let re = static_regex(r#"(?s)<pre><code(?: class="language-([^"]*)")?>(.*?)</code></pre>"#);
    re.replace_all(html, |caps: &regex::Captures<'_>| {
        let language = caps.get(1).map(|m| html_unescape_basic(m.as_str()));
        let raw_code = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let code = html_unescape_basic(raw_code);
        highlight_code_to_html(language.as_deref(), &code)
    })
    .into_owned()
}

fn transform_math_hooks(html: &str) -> String {
    let inline_re = static_regex(r#"(?s)<span class="papyrion-math-inline">(.*?)</span>"#);
    let with_inline = inline_re.replace_all(html, |caps: &regex::Captures<'_>| {
        let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        format!(
            "<span class=\"papyrion-math-inline\" data-papyrion-math=\"{inner}\" data-papyrion-display=\"false\">{inner}</span>"
        )
    });
    let block_re = static_regex(r#"(?s)<div class="papyrion-math-block">(.*?)</div>"#);
    block_re
        .replace_all(&with_inline, |caps: &regex::Captures<'_>| {
            let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            format!(
                "<div class=\"papyrion-math-block math-block\" data-papyrion-math=\"{inner}\" data-papyrion-display=\"true\">{inner}</div>"
            )
        })
        .into_owned()
}

fn extract_html_attr(attrs: &str, name: &str) -> Option<String> {
    let pattern = format!(r#"\b{}="([^"]*)""#, regex::escape(name));
    let re = Regex::new(&pattern).ok()?;
    let caps = re.captures(attrs)?;
    caps.get(1).map(|m| html_unescape_basic(m.as_str()))
}

fn strip_tags(html: &str) -> String {
    let re = static_regex(r#"<[^>]*>"#);
    html_unescape_basic(&re.replace_all(html, ""))
}

fn external_video_embed(url: &str) -> Option<(&'static str, String)> {
    let lower = url.to_ascii_lowercase();
    if lower.contains("youtube.com") || lower.contains("youtu.be") {
        if let Some(id) = youtube_video_id(url) {
            return Some(("YouTube", id));
        }
    }
    if lower.contains("vimeo.com") {
        if let Some(id) = vimeo_video_id(url) {
            return Some(("Vimeo", id));
        }
    }
    None
}

fn youtube_video_id(url: &str) -> Option<String> {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    if let Some(rest) = without_scheme.strip_prefix("youtu.be/") {
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if !id.is_empty() {
            return Some(id);
        }
    }
    let (path, query) = without_scheme
        .split_once('?')
        .map(|(p, q)| (p, Some(q)))
        .unwrap_or((without_scheme, None));
    for segment in path.split('/') {
        if let Some(rest) = segment.strip_prefix("shorts/") {
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !id.is_empty() {
                return Some(id);
            }
        }
        if let Some(rest) = segment.strip_prefix("embed/") {
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    if let Some(query) = query {
        for pair in query.split('&') {
            if let Some(v) = pair.strip_prefix("v=") {
                let id: String = v
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .collect();
                if !id.is_empty() {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn vimeo_video_id(url: &str) -> Option<String> {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let without_query = without_scheme
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(without_scheme);
    for segment in without_query.split('/').rev() {
        let id: String = segment.chars().take_while(|c| c.is_ascii_digit()).collect();
        if id.len() >= 5 && id.len() == segment.len() {
            return Some(id);
        }
    }
    None
}

struct RenderCtx<'a> {
    store: &'a LocalStorageBackend,
    doc_rel: &'a RelPath,
    options: &'a HtmlBuildOptions,
    assets_dir: Option<PathBuf>,
    warnings: Vec<String>,
    namer: AssetNamer,
    written_assets: HashMap<String, String>,
    assets_copied_bytes: u64,
}

impl<'a> RenderCtx<'a> {
    fn asset_url_for(&mut self, rel: &RelPath) -> Result<String, DomainError> {
        let key = rel.as_str().to_string();
        if let Some(name) = self.written_assets.get(&key) {
            return Ok(format!("./assets/{name}"));
        }
        let dir = self.assets_dir.clone().ok_or_else(|| {
            DomainError::Export(
                "asset-linked export requires an assets output directory".to_string(),
            )
        })?;
        fs::create_dir_all(&dir)
            .map_err(|e| DomainError::io(format!("create assets dir {}", dir.display()), e))?;
        let bytes = self.read_bytes(rel)?;
        let name = self.namer.bundled_name(&key);
        atomic_write_bytes(&dir.join(&name), &bytes)?;
        self.assets_copied_bytes += bytes.len() as u64;
        self.written_assets.insert(key, name.clone());
        Ok(format!("./assets/{name}"))
    }

    fn read_bytes(&self, rel: &RelPath) -> Result<Vec<u8>, DomainError> {
        let path = self.store.resolve_safe_path(rel)?;
        fs::read(&path).map_err(|e| DomainError::io(format!("read asset {}", path.display()), e))
    }

    fn media_card(&self, kind: &str, title: &str, location: &str, url: Option<&str>) -> String {
        let location_html = match url {
            Some(url) => format!(
                "<a href=\"{0}\" rel=\"noopener noreferrer\">{0}</a>",
                html_escape(url)
            ),
            None => html_escape(location),
        };
        format!(
            "<div class=\"media-reference-card\"><span class=\"media-kind\">[{kind}]</span><span class=\"media-title\">{}</span><span class=\"media-path\">{location_html}</span></div>",
            html_escape(title)
        )
    }

    fn render_board(
        &mut self,
        rel: &RelPath,
        caption: Option<&str>,
    ) -> Result<String, DomainError> {
        let label = caption
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| rel.file_name());
        let path = self.store.resolve_safe_path(rel)?;
        let json = match fs::read_to_string(&path) {
            Ok(json) => json,
            Err(e) => {
                self.warnings.push(format!(
                    "Could not read Excalidraw board {}: {e}",
                    rel.as_str()
                ));
                return Ok(self.media_card("Board", label, rel.as_str(), None));
            }
        };
        match render_excalidraw_svg(&json) {
            Ok(svg) => Ok(format!(
                "<figure class=\"excalidraw-figure\">{svg}<figcaption>{}</figcaption></figure>",
                html_escape(label)
            )),
            Err(e) => {
                self.warnings.push(format!(
                    "Could not render Excalidraw board {}: {e}",
                    rel.as_str()
                ));
                Ok(self.media_card("Board", label, rel.as_str(), None))
            }
        }
    }

    fn render_image_tag(
        &mut self,
        rel: &RelPath,
        alt: &str,
        title: Option<&str>,
        raw_target: &str,
    ) -> Result<String, DomainError> {
        let media_kind = classify_media(rel);
        match media_kind {
            MediaKind::Board => self.render_board(rel, Some(alt)),
            MediaKind::Video => self.render_media_embed(rel, MediaKind::Video, alt, raw_target),
            MediaKind::Audio => self.render_media_embed(rel, MediaKind::Audio, alt, raw_target),
            MediaKind::Image => {
                let src = if self.options.self_contained || self.options.print_mode {
                    let bytes = self.read_bytes(rel)?;
                    data_uri(&mime_for(rel), &bytes)
                } else {
                    self.asset_url_for(rel)?
                };
                let mut out = format!(
                    "<img src=\"{}\" alt=\"{}\" class=\"doc-image\"",
                    html_escape(&src),
                    html_escape(alt)
                );
                if let Some(title) = title.filter(|t| !t.trim().is_empty()) {
                    out.push_str(&format!(" title=\"{}\"", html_escape(title)));
                }
                out.push_str(" />");
                Ok(out)
            }
            MediaKind::Attachment => {
                Ok(self.media_card("Image", alt_or_name(alt, rel), rel.as_str(), None))
            }
        }
    }

    fn render_media_embed(
        &mut self,
        rel: &RelPath,
        kind: MediaKind,
        label: &str,
        raw_target: &str,
    ) -> Result<String, DomainError> {
        let kind_label = match kind {
            MediaKind::Video => "Video",
            MediaKind::Audio => "Audio",
            _ => "Media",
        };
        let display_label = if label.trim().is_empty() {
            rel.file_name().to_string()
        } else {
            label.trim().to_string()
        };
        if self.options.print_mode {
            return Ok(self.media_card(kind_label, &display_label, rel.as_str(), None));
        }
        if self.options.self_contained {
            let bytes = self.read_bytes(rel)?;
            if bytes.len() > SELF_CONTAINED_MEDIA_LIMIT {
                self.warnings.push(format!(
                    "{kind_label} '{}' is larger than 5 MB and was rendered as a media reference card in the self-contained HTML export",
                    rel.as_str()
                ));
                let location = if raw_target.starts_with("papyrion-asset://") {
                    rel.as_str()
                } else {
                    raw_target
                };
                return Ok(self.media_card(kind_label, &display_label, location, None));
            }
            let src = data_uri(&mime_for(rel), &bytes);
            let tag = match kind {
                MediaKind::Video => format!(
                    "<video controls preload=\"metadata\" src=\"{}\"></video>",
                    html_escape(&src)
                ),
                _ => format!(
                    "<audio controls preload=\"metadata\" src=\"{}\"></audio>",
                    html_escape(&src)
                ),
            };
            return Ok(format!(
                "<figure class=\"doc-media doc-{}-media\">{tag}<figcaption>{}</figcaption></figure>",
                if kind == MediaKind::Video { "video" } else { "audio" },
                html_escape(&display_label)
            ));
        }
        let asset_url = self.asset_url_for(rel)?;
        let mime = mime_for(rel);
        let tag = match kind {
            MediaKind::Video => format!(
                "<video controls preload=\"metadata\"><source src=\"{}\" type=\"{}\" />Your browser does not support embedded video.</video>",
                html_escape(&asset_url),
                html_escape(&mime)
            ),
            _ => format!(
                "<audio controls preload=\"metadata\"><source src=\"{}\" type=\"{}\" />Your browser does not support embedded audio.</audio>",
                html_escape(&asset_url),
                html_escape(&mime)
            ),
        };
        Ok(format!(
            "<figure class=\"doc-media doc-{}-media\">{tag}<figcaption>{}</figcaption></figure>",
            if kind == MediaKind::Video {
                "video"
            } else {
                "audio"
            },
            html_escape(&display_label)
        ))
    }

    fn render_attachment_link(
        &mut self,
        rel: &RelPath,
        inner_html: &str,
        raw_target: &str,
    ) -> Result<String, DomainError> {
        let label = if inner_html.trim().is_empty() {
            rel.file_name().to_string()
        } else {
            strip_tags(inner_html)
        };
        if self.options.print_mode {
            let location = if raw_target.starts_with("papyrion-asset://") {
                rel.as_str()
            } else {
                raw_target
            };
            return Ok(self.media_card("Attachment", &label, location, None));
        }
        if self.options.self_contained {
            let bytes = self.read_bytes(rel)?;
            if bytes.len() > SELF_CONTAINED_MEDIA_LIMIT {
                self.warnings.push(format!(
                    "Attachment '{}' is larger than 5 MB and was rendered as a media reference card",
                    rel.as_str()
                ));
                return Ok(self.media_card("Attachment", &label, rel.as_str(), None));
            }
            let src = data_uri(&mime_for(rel), &bytes);
            return Ok(format!(
                "<a href=\"{}\" download=\"{}\" class=\"attachment-link\">{}</a>",
                html_escape(&src),
                html_escape(rel.file_name()),
                inner_html
            ));
        }
        let asset_url = self.asset_url_for(rel)?;
        Ok(format!(
            "<a href=\"{}\" class=\"attachment-link\">{}</a>",
            html_escape(&asset_url),
            inner_html
        ))
    }

    fn render_missing_asset(&self, label: &str, target: &str) -> String {
        format!(
            "<span class=\"missing-asset-card\">[Missing asset] {} <code>{}</code></span>",
            html_escape(label),
            html_escape(target)
        )
    }

    fn render_external_media_card(&mut self, kind: &str, label: &str, url: &str) -> String {
        self.warnings.push(format!(
            "External {kind} '{}' was rendered as a media reference card for offline portability",
            url
        ));
        self.media_card(kind, label_or_url(label, url), url, Some(url))
    }

    fn transform_media_tags(&mut self, html: &str) -> Result<String, DomainError> {
        // Handle <img> tags emitted by the Markdown renderer.
        let img_re = static_regex(r#"(?s)<img\b([^>]*?)/?>"#);
        let mut img_replacements: Vec<(String, String)> = Vec::new();
        for caps in img_re.captures_iter(html) {
            let Some(full) = caps.get(0) else { continue };
            let attrs = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let Some(src) = extract_html_attr(attrs, "src") else {
                continue;
            };
            let alt = extract_html_attr(attrs, "alt").unwrap_or_default();
            let title = extract_html_attr(attrs, "title");
            let tag = full.as_str().to_string();
            let replacement = if src.starts_with("data:") {
                tag.clone()
            } else if src.starts_with("papyrion-asset://") {
                match resolve_local_file(self.store, self.doc_rel, &src) {
                    Some(rel) => self.render_image_tag(&rel, &alt, title.as_deref(), &src)?,
                    None => {
                        self.warnings.push(format!(
                            "Missing local asset referenced from {}: {}",
                            self.doc_rel, src
                        ));
                        self.render_missing_asset(alt_or_name(&alt, self.doc_rel), &src)
                    }
                }
            } else if is_external_or_special(&src) {
                if src.starts_with('#') {
                    tag.clone()
                } else {
                    self.render_external_media_card("Image", &alt, &src)
                }
            } else {
                match resolve_local_file(self.store, self.doc_rel, &src) {
                    Some(rel) => self.render_image_tag(&rel, &alt, title.as_deref(), &src)?,
                    None => {
                        self.warnings.push(format!(
                            "Missing local asset referenced from {}: {}",
                            self.doc_rel, src
                        ));
                        self.render_missing_asset(alt_or_name(&alt, self.doc_rel), &src)
                    }
                }
            };
            img_replacements.push((tag, replacement));
        }
        let mut out = html.to_string();
        for (from, to) in img_replacements {
            out = out.replacen(&from, &to, 1);
        }

        // Handle <a href> tags.
        let link_re = static_regex(r#"(?s)<a href="([^"]*)"[^>]*>(.*?)</a>"#);
        let mut replacements: Vec<(String, String)> = Vec::new();
        for caps in link_re.captures_iter(&out) {
            let Some(full) = caps.get(0) else { continue };
            let href = html_unescape_basic(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
            let inner = caps.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            let full_text = full.as_str().to_string();
            let replacement: Option<String> = if href.starts_with('#') || href.is_empty() {
                None
            } else if href.starts_with("papyrion-asset://") || !is_external_or_special(&href) {
                match resolve_local_file(self.store, self.doc_rel, &href) {
                    Some(rel) => match classify_media(&rel) {
                        MediaKind::Board => {
                            Some(self.render_board(&rel, Some(&strip_tags(&inner)))?)
                        }
                        MediaKind::Image => {
                            let alt = strip_tags(&inner);
                            Some(self.render_image_tag(&rel, &alt, None, &href)?)
                        }
                        MediaKind::Video => Some(self.render_media_embed(
                            &rel,
                            MediaKind::Video,
                            &strip_tags(&inner),
                            &href,
                        )?),
                        MediaKind::Audio => Some(self.render_media_embed(
                            &rel,
                            MediaKind::Audio,
                            &strip_tags(&inner),
                            &href,
                        )?),
                        MediaKind::Attachment => {
                            if rel.is_markdown() {
                                None
                            } else {
                                Some(self.render_attachment_link(&rel, &inner, &href)?)
                            }
                        }
                    },
                    None => {
                        if !rel_is_ignorable_link(&href) {
                            self.warnings.push(format!(
                                "Missing local asset referenced from {}: {}",
                                self.doc_rel, href
                            ));
                            Some(self.render_missing_asset(&strip_tags(&inner), &href))
                        } else {
                            None
                        }
                    }
                }
            } else if let Some((provider, id)) = external_video_embed(&href) {
                let label = strip_tags(&inner);
                if self.options.print_mode {
                    Some(self.media_card("Video", label_or_url(&label, &href), &href, Some(&href)))
                } else {
                    Some(self.render_video_embed(provider, &id, &label, &href))
                }
            } else if is_video_audio_url(&href) {
                Some(self.render_external_media_card("Video", &strip_tags(&inner), &href))
            } else {
                Some(format!(
                    "<a href=\"{}\" class=\"external-link\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                    html_escape(&href),
                    inner
                ))
            };
            if let Some(new_html) = replacement {
                if new_html != full_text {
                    replacements.push((full_text, new_html));
                }
            }
        }
        for (from, to) in replacements {
            out = out.replacen(&from, &to, 1);
        }
        Ok(out)
    }

    fn render_video_embed(&self, provider: &str, id: &str, label: &str, url: &str) -> String {
        let (embed_src, _) = match provider {
            "YouTube" => (
                format!("https://www.youtube-nocookie.com/embed/{id}"),
                "youtube",
            ),
            _ => (format!("https://player.vimeo.com/video/{id}"), "vimeo"),
        };
        let title = if label.trim().is_empty() {
            format!("{provider} video")
        } else {
            label.trim().to_string()
        };
        format!(
            "<figure class=\"media-embed\"><iframe src=\"{}\" title=\"{}\" loading=\"lazy\" allow=\"accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture\" allowfullscreen></iframe><figcaption><a href=\"{}\" rel=\"noopener noreferrer\">{}</a></figcaption></figure>",
            html_escape(&embed_src),
            html_escape(&title),
            html_escape(url),
            html_escape(&title)
        )
    }
}

fn alt_or_name<'a>(alt: &'a str, rel: &'a RelPath) -> &'a str {
    if alt.trim().is_empty() {
        rel.file_name()
    } else {
        alt
    }
}

fn label_or_url<'a>(label: &'a str, url: &'a str) -> &'a str {
    if label.trim().is_empty() {
        url
    } else {
        label
    }
}

fn rel_is_ignorable_link(href: &str) -> bool {
    let trimmed = href.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return true;
    }
    // A link to another Markdown note is not an asset; keep it untouched.
    let lower = trimmed.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn is_video_audio_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let without_query = lower.split(['?', '#']).next().unwrap_or(&lower);
    [
        ".mp4", ".webm", ".mov", ".mkv", ".avi", ".mp3", ".wav", ".ogg", ".flac", ".m4a", ".aac",
    ]
    .iter()
    .any(|ext| without_query.ends_with(ext))
}

fn collect_toc(body_html: &str) -> Option<String> {
    let heading_re = static_regex(r#"(?s)<h([1-6]) id="([^"]*)">(.*?)</h[1-6]>"#);
    let tags_re = static_regex(r#"<[^>]*>"#);
    let mut items = String::new();
    let mut count = 0usize;
    for caps in heading_re.captures_iter(body_html) {
        let level = caps.get(1).map(|m| m.as_str()).unwrap_or("1");
        let id = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let inner = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        let text = html_unescape_basic(&tags_re.replace_all(inner, ""));
        if id.is_empty() || text.trim().is_empty() {
            continue;
        }
        count += 1;
        items.push_str(&format!(
            "<li class=\"toc-level-{level}\"><a href=\"#{}\">{}</a></li>",
            id,
            html_escape(text.trim())
        ));
    }
    if count == 0 {
        None
    } else {
        Some(format!(
            "<nav class=\"doc-toc\" aria-label=\"Table of contents\"><h2>Contents</h2><ul>{items}</ul></nav>"
        ))
    }
}

fn render_metadata_header(metadata: &papyrion_core::DocumentMetadata, doc_rel: &RelPath) -> String {
    let title = metadata.display_title(doc_rel.stem());
    let mut out = String::new();
    out.push_str("<header class=\"doc-header\">");
    out.push_str("<p class=\"doc-kicker\">Papyrion Document</p>");
    out.push_str(&format!(
        "<h1 class=\"doc-title\">{}</h1>",
        html_escape(&title)
    ));
    if let Some(description) = metadata
        .description
        .as_deref()
        .filter(|d| !d.trim().is_empty())
    {
        out.push_str(&format!(
            "<p class=\"doc-description\">{}</p>",
            html_escape(description)
        ));
    }
    let mut meta_items: Vec<String> = Vec::new();
    if let Some(status) = metadata.status.as_deref().filter(|s| !s.trim().is_empty()) {
        meta_items.push(format!(
            "<span class=\"doc-status\">{}</span>",
            html_escape(status)
        ));
    }
    if let Some(created) = metadata.created.as_deref().filter(|s| !s.trim().is_empty()) {
        meta_items.push(format!(
            "<span class=\"doc-date\"><strong>Created</strong> {}</span>",
            html_escape(created)
        ));
    }
    if let Some(updated) = metadata.updated.as_deref().filter(|s| !s.trim().is_empty()) {
        meta_items.push(format!(
            "<span class=\"doc-date\"><strong>Updated</strong> {}</span>",
            html_escape(updated)
        ));
    }
    for tag in &metadata.tags {
        if !tag.trim().is_empty() {
            meta_items.push(format!(
                "<span class=\"doc-tag\">#{}</span>",
                html_escape(tag.trim())
            ));
        }
    }
    if !meta_items.is_empty() {
        out.push_str("<div class=\"doc-meta\">");
        for item in meta_items {
            out.push_str(&item);
        }
        out.push_str("</div>");
    }
    out.push_str("</header>");
    out
}

fn editorial_base_css() -> &'static str {
    r#":root {
  --color-bg-app: #F5F1E8;
  --color-bg-surface: #EFEAE0;
  --color-bg-elevated: #FAF7F0;
  --color-bg-hover: #E6E0D3;
  --color-text-primary: #1E2021;
  --color-text-secondary: #5B5954;
  --color-text-muted: #84817A;
  --color-accent-copper: #A55B3A;
  --color-accent-slate: #4D6A77;
  --color-accent-sage: #556249;
  --color-border: #D4CDC0;
  --color-border-subtle: #E2DCD0;
  --color-code-bg: #EAE4D8;
  --color-code-border: #D4CDC0;
  --color-danger: #B0433A;
  --font-ui: 'IBM Plex Sans', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
  --font-editorial: 'Source Serif 4', Georgia, 'Times New Roman', serif;
  --font-mono: 'IBM Plex Mono', ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  --radius-xs: 3px;
  --radius-sm: 4px;
  --radius-md: 6px;
}
* { box-sizing: border-box; }
html { background: var(--color-bg-app); }
body {
  margin: 0;
  background: var(--color-bg-app);
  color: var(--color-text-primary);
  font-family: var(--font-editorial);
  font-size: 17px;
  line-height: 1.7;
  -webkit-font-smoothing: antialiased;
}
.papyrion-document {
  max-width: 860px;
  margin: 0 auto;
  padding: 56px 48px 88px;
  background: var(--color-bg-elevated);
  border-left: 1px solid var(--color-border-subtle);
  border-right: 1px solid var(--color-border-subtle);
  min-height: 100vh;
}
.doc-header {
  border-bottom: 1px solid var(--color-border);
  padding-bottom: 22px;
  margin-bottom: 30px;
}
.doc-kicker {
  font-family: var(--font-mono);
  font-size: 11px;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--color-accent-copper);
  margin: 0 0 10px;
}
.doc-title {
  font-family: var(--font-editorial);
  font-size: 2.35rem;
  line-height: 1.15;
  font-weight: 700;
  margin: 0 0 12px;
  color: var(--color-text-primary);
}
.doc-description {
  font-size: 1.08rem;
  color: var(--color-text-secondary);
  margin: 0 0 16px;
}
.doc-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 12px;
  align-items: center;
  font-family: var(--font-ui);
  font-size: 12.5px;
  color: var(--color-text-secondary);
}
.doc-status {
  font-family: var(--font-mono);
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--color-accent-sage);
  border: 1px solid var(--color-accent-sage);
  border-radius: var(--radius-xs);
  padding: 1px 7px;
}
.doc-tag {
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--color-accent-slate);
  background: rgba(77, 106, 119, 0.10);
  border-radius: var(--radius-xs);
  padding: 1px 7px;
}
.doc-date strong {
  font-weight: 600;
  color: var(--color-text-muted);
  margin-right: 4px;
}
.doc-toc {
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  background: var(--color-bg-app);
  padding: 16px 20px;
  margin: 0 0 30px;
  font-family: var(--font-ui);
  font-size: 13.5px;
}
.doc-toc h2 {
  font-family: var(--font-mono);
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.1em;
  color: var(--color-text-muted);
  margin: 0 0 8px;
  border: 0;
  padding: 0;
}
.doc-toc ul { list-style: none; margin: 0; padding: 0; }
.doc-toc li { margin: 3px 0; padding-left: 0; }
.doc-toc .toc-level-2 { padding-left: 14px; }
.doc-toc .toc-level-3 { padding-left: 28px; }
.doc-toc .toc-level-4, .doc-toc .toc-level-5, .doc-toc .toc-level-6 { padding-left: 42px; }
.doc-toc a { color: var(--color-text-secondary); text-decoration: none; }
.doc-toc a:hover { color: var(--color-accent-copper); text-decoration: underline; }
.papyrion-content h1, .papyrion-content h2, .papyrion-content h3,
.papyrion-content h4, .papyrion-content h5, .papyrion-content h6 {
  font-family: var(--font-editorial);
  color: var(--color-text-primary);
  line-height: 1.25;
  margin: 1.8em 0 0.55em;
  font-weight: 700;
}
.papyrion-content h2 {
  font-size: 1.55rem;
  border-bottom: 1px solid var(--color-border-subtle);
  padding-bottom: 0.25em;
}
.papyrion-content h3 { font-size: 1.25rem; }
.papyrion-content h4 { font-size: 1.08rem; }
.papyrion-content p { margin: 0 0 1.1em; }
.papyrion-content a { color: var(--color-accent-slate); text-decoration: underline; text-underline-offset: 2px; }
.papyrion-content a:hover { color: var(--color-accent-copper); }
.papyrion-content strong { font-weight: 700; }
.papyrion-content hr {
  border: 0;
  border-top: 1px solid var(--color-border);
  margin: 2em 0;
}
.papyrion-content blockquote {
  margin: 1.4em 0;
  padding: 10px 18px;
  border-left: 3px solid var(--color-accent-copper);
  background: var(--color-bg-app);
  color: var(--color-text-secondary);
  border-radius: 0 var(--radius-xs) var(--radius-xs) 0;
}
.papyrion-content blockquote p:last-child { margin-bottom: 0; }
.papyrion-content code {
  font-family: var(--font-mono);
  font-size: 0.88em;
  background: var(--color-code-bg);
  border: 1px solid var(--color-code-border);
  border-radius: var(--radius-xs);
  padding: 0.1em 0.32em;
}
.papyrion-content pre.code-block {
  font-family: var(--font-mono);
  font-size: 13.5px;
  line-height: 1.55;
  background: var(--color-code-bg);
  border: 1px solid var(--color-code-border);
  border-radius: var(--radius-sm);
  padding: 14px 16px;
  overflow-x: auto;
  margin: 1.4em 0;
  white-space: pre;
  tab-size: 4;
}
.papyrion-content pre.code-block code {
  background: transparent;
  border: 0;
  padding: 0;
  font-size: inherit;
  color: var(--color-text-primary);
  white-space: pre;
}
.papyrion-content table {
  width: 100%;
  border-collapse: collapse;
  margin: 1.5em 0;
  font-family: var(--font-ui);
  font-size: 14px;
}
.papyrion-content th, .papyrion-content td {
  border: 1px solid var(--color-border);
  padding: 7px 10px;
  vertical-align: top;
}
.papyrion-content th {
  background: var(--color-bg-surface);
  font-weight: 600;
  text-align: left;
}
.papyrion-content tbody tr:nth-child(even) { background: rgba(239, 234, 224, 0.45); }
.papyrion-content ul, .papyrion-content ol { margin: 0 0 1.1em; padding-left: 1.6em; }
.papyrion-content li { margin: 0.28em 0; }
.papyrion-content input[type="checkbox"] { margin-right: 0.45em; accent-color: var(--color-accent-copper); }
.papyrion-content img.doc-image {
  display: block;
  max-width: 100%;
  height: auto;
  margin: 1.25em auto;
  border: 1px solid var(--color-border-subtle);
  border-radius: var(--radius-sm);
  background: var(--color-bg-app);
}
.papyrion-content figure { margin: 1.5em 0; text-align: center; }
.papyrion-content figcaption {
  font-family: var(--font-ui);
  font-size: 12.5px;
  color: var(--color-text-muted);
  margin-top: 8px;
}
.excalidraw-figure .papyrion-excalidraw-svg {
  max-width: 100%;
  height: auto;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  background: var(--color-bg-elevated);
}
.doc-media video, .doc-media audio {
  max-width: 100%;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  background: var(--color-bg-app);
}
.doc-media audio { width: 100%; }
.media-embed iframe {
  width: 100%;
  aspect-ratio: 16 / 9;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  background: var(--color-bg-app);
}
.media-reference-card {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 6px 10px;
  border: 1px solid var(--color-border);
  border-left: 3px solid var(--color-accent-slate);
  border-radius: var(--radius-sm);
  background: var(--color-bg-app);
  padding: 11px 14px;
  margin: 1.1em 0;
  font-family: var(--font-ui);
  font-size: 13px;
  line-height: 1.45;
  text-align: left;
  break-inside: avoid;
}
.media-reference-card .media-kind {
  font-family: var(--font-mono);
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--color-accent-copper);
  font-weight: 600;
}
.media-reference-card .media-title { color: var(--color-text-primary); font-weight: 600; }
.media-reference-card .media-path {
  color: var(--color-text-secondary);
  word-break: break-all;
  font-family: var(--font-mono);
  font-size: 12px;
}
.media-reference-card .media-path a { color: var(--color-accent-slate); }
.missing-asset-card {
  display: inline-block;
  border: 1px dashed var(--color-danger);
  border-radius: var(--radius-xs);
  padding: 2px 7px;
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--color-danger);
  background: rgba(176, 67, 58, 0.06);
}
.papyrion-math-block, .math-block {
  display: block;
  text-align: center;
  margin: 1.3em 0;
  overflow-x: auto;
}
.footnote {
  font-size: 0.9em;
  border-top: 1px solid var(--color-border-subtle);
  padding-top: 8px;
  color: var(--color-text-secondary);
}
.doc-footer {
  margin-top: 48px;
  padding-top: 14px;
  border-top: 1px solid var(--color-border-subtle);
  font-family: var(--font-mono);
  font-size: 11px;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--color-text-muted);
}
.katex-display { margin: 0.6em 0; }
@media (max-width: 720px) {
  .papyrion-document { padding: 32px 20px 64px; border: 0; }
  .doc-title { font-size: 1.8rem; }
}
"#
}

fn print_css(layout: &PdfLayoutOptions) -> String {
    format!(
        r#"
/* Papyrion print / PDF export */
@page {{
  size: {};
  margin: {};
}}
html, body {{
  background: var(--color-bg-elevated);
  font-size: 10.5pt;
  line-height: 1.55;
}}
.papyrion-document {{
  max-width: none;
  margin: 0;
  padding: 0;
  border: 0;
  background: transparent;
  min-height: 0;
}}
.doc-header {{ margin-bottom: 18pt; padding-bottom: 12pt; }}
.doc-title {{ font-size: 22pt; }}
.doc-description {{ font-size: 11pt; }}
.doc-toc {{ break-inside: avoid; margin-bottom: 16pt; }}
pre, blockquote, table, .math-block, figure {{
  break-inside: avoid;
}}
h1, h2, h3 {{
  break-after: avoid;
}}
pre.code-block, .papyrion-content pre.code-block {{
  overflow: visible;
  white-space: pre-wrap;
  word-break: break-word;
  font-size: 8.5pt;
}}
.papyrion-content img.doc-image {{ max-height: 6.5in; width: auto; }}
.excalidraw-figure .papyrion-excalidraw-svg {{ max-height: 6in; }}
.media-reference-card {{
  border: 1px solid #D4CDC0;
  background: #F5F1E8;
}}
.media-embed {{ display: none; }}
.doc-footer {{ margin-top: 24pt; }}
a {{ color: inherit; }}
"#,
        layout.css_size(),
        layout.css_margin()
    )
}

fn inject_script_safe(js: &str) -> String {
    js.replace("</script", "<\\/script")
}

fn build_full_html(
    metadata: &papyrion_core::DocumentMetadata,
    doc_rel: &RelPath,
    body_html: &str,
    toc_html: Option<&str>,
    options: &HtmlBuildOptions,
) -> String {
    let title = metadata.display_title(doc_rel.stem());
    let header = render_metadata_header(metadata, doc_rel);
    let mut css = String::from(editorial_base_css());
    if options.print_mode {
        let layout = options.pdf_layout.clone().unwrap_or_default();
        css.push_str(&print_css(&layout));
    }
    let toc = toc_html.unwrap_or("");
    let body_class = if options.print_mode {
        "papyrion-export papyrion-print"
    } else {
        "papyrion-export"
    };
    let katex_css = KATEX_OFFLINE_CSS;
    let katex_js = inject_script_safe(KATEX_JS);
    let auto_render_js = inject_script_safe(KATEX_AUTO_RENDER_JS);
    let math_bootstrap = r#"(function () {
  function renderPapyrionMath() {
    var nodes = document.querySelectorAll('[data-papyrion-math]');
    for (var i = 0; i < nodes.length; i += 1) {
      var el = nodes[i];
      var tex = el.getAttribute('data-papyrion-math');
      if (!tex || !window.katex) { continue; }
      var displayMode = el.getAttribute('data-papyrion-display') === 'true';
      try {
        window.katex.render(tex, el, { displayMode: displayMode, throwOnError: false });
        el.removeAttribute('data-papyrion-math');
      } catch (err) {
        /* leave the LaTeX source visible as fallback */
      }
    }
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', renderPapyrionMath);
  } else {
    renderPapyrionMath();
  }
  window.addEventListener('load', renderPapyrionMath);
})();"#;
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\" />\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n<title>{title}</title>\n<style id=\"papyrion-editorial-css\">{css}</style>\n<style id=\"papyrion-katex-css\">{katex_css}</style>\n</head>\n<body class=\"{body_class}\">\n<main class=\"papyrion-document\">\n{header}\n{toc}\n<article class=\"papyrion-content\">\n{body_html}\n</article>\n<footer class=\"doc-footer\">Exported from Papyrion — offline portable document</footer>\n</main>\n<noscript><p class=\"math-noscript-note\">Mathematical formulas are displayed as LaTeX source when JavaScript is disabled.</p></noscript>\n<script id=\"papyrion-katex-bundle\">{katex_js}</script>\n<script id=\"papyrion-katex-autorender-bundle\">{auto_render_js}</script>\n<script id=\"papyrion-math-bootstrap\">{math_bootstrap}</script>\n</body>\n</html>\n",
        title = html_escape(&title),
    )
}

/// Builds a complete HTML5 document for `doc_path`. Used by both HTML and PDF
/// exports. When `options.self_contained` is false, referenced local media are
/// copied into `assets_output_dir` and linked with `./assets/...` URLs.
pub fn build_html_document(
    store: &LocalStorageBackend,
    doc_path: &RelPath,
    options: &HtmlBuildOptions,
    assets_output_dir: Option<&Path>,
) -> Result<BuiltHtmlDocument, DomainError> {
    if !options.self_contained && !options.print_mode && assets_output_dir.is_none() {
        return Err(DomainError::Validation(
            "assets_output_dir is required for asset-linked HTML export".to_string(),
        ));
    }
    let payload = store.read_document(doc_path)?;
    let catalog = build_link_catalog(store);
    let (body_with_links, _changed) =
        convert_wikilinks_to_relative_links(&payload.body_content, doc_path.as_str(), &catalog);
    let rendered = render_markdown_html(&body_with_links)?;
    let sanitized = sanitize_markdown_fragment(&rendered);
    let highlighted = highlight_code_blocks(&sanitized);
    let math_transformed = transform_math_hooks(&highlighted);

    let mut ctx = RenderCtx {
        store,
        doc_rel: doc_path,
        options,
        assets_dir: if options.self_contained || options.print_mode {
            None
        } else {
            assets_output_dir.map(Path::to_path_buf)
        },
        warnings: Vec::new(),
        namer: AssetNamer::default(),
        written_assets: HashMap::new(),
        assets_copied_bytes: 0,
    };
    let body_html = ctx.transform_media_tags(&math_transformed)?;
    let toc_html = if options.include_toc {
        collect_toc(&body_html)
    } else {
        None
    };
    let html = build_full_html(
        &payload.metadata,
        doc_path,
        &body_html,
        toc_html.as_deref(),
        options,
    );
    Ok(BuiltHtmlDocument {
        html,
        warnings: ctx.warnings,
        assets_copied_bytes: ctx.assets_copied_bytes,
    })
}

/// Exports a document as HTML (self-contained single file or asset-linked
/// folder). Asset-linked mode treats `outputPath` as either a destination
/// folder or an `.html` file path whose parent receives `assets/`.
pub(crate) async fn export_html(
    store: &LocalStorageBackend,
    request: &ExportRequest,
    warnings: &mut Vec<String>,
) -> Result<ExportResult, DomainError> {
    let doc_path_str = request
        .doc_path
        .as_deref()
        .ok_or_else(|| DomainError::Export("docPath is required for HTML export".to_string()))?;
    let doc_rel = RelPath::parse(doc_path_str)?;
    let options = request.html.clone().unwrap_or_default();
    let output_path = PathBuf::from(&request.output_path);

    if options.self_contained {
        let build_options = HtmlBuildOptions::web(true, options.include_toc);
        let built = build_html_document(store, &doc_rel, &build_options, None)?;
        atomic_write_bytes(&output_path, built.html.as_bytes())?;
        warnings.extend(built.warnings);
        return Ok(ExportResult {
            output_path: request.output_path.clone(),
            format: ExportFormat::Html,
            bytes_written: built.html.len() as u64,
            warnings: std::mem::take(warnings),
            fallback_print_html_path: None,
        });
    }

    // Asset-linked folder mode.
    let output_lower = request.output_path.to_ascii_lowercase();
    let (html_file, output_dir) =
        if output_lower.ends_with(".html") || output_lower.ends_with(".htm") {
            let dir = output_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            (output_path.clone(), dir)
        } else {
            let stem = doc_rel.stem().to_string();
            (
                output_path.join(format!("{stem}.html")),
                output_path.clone(),
            )
        };
    let assets_dir = output_dir.join("assets");
    fs::create_dir_all(&output_dir)
        .map_err(|e| DomainError::io(format!("create output dir {}", output_dir.display()), e))?;
    let build_options = HtmlBuildOptions::web(false, options.include_toc);
    let built = build_html_document(store, &doc_rel, &build_options, Some(&assets_dir))?;
    atomic_write_bytes(&html_file, built.html.as_bytes())?;
    warnings.extend(built.warnings);
    Ok(ExportResult {
        output_path: request.output_path.clone(),
        format: ExportFormat::Html,
        bytes_written: built.html.len() as u64 + built.assets_copied_bytes,
        warnings: std::mem::take(warnings),
        fallback_print_html_path: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_youtube_and_vimeo_ids() {
        assert_eq!(
            youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            youtube_video_id("https://youtu.be/abc123XYZ_-").as_deref(),
            Some("abc123XYZ_-")
        );
        assert_eq!(
            vimeo_video_id("https://vimeo.com/76979871").as_deref(),
            Some("76979871")
        );
        assert_eq!(external_video_embed("https://example.com/x"), None);
    }

    #[test]
    fn sanitizes_scripts_and_events() {
        let out = sanitize_markdown_fragment(
            "<p>safe</p><script>alert(1)</script><img src=\"x\" onerror=\"alert(2)\">",
        );
        assert!(!out.contains("<script"));
        assert!(!out.contains("onerror"));
        assert!(out.contains("<p>safe</p>"));
    }
}

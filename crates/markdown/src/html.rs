//! Markdown-to-HTML renderer used by exports.
//!
//! Math spans are emitted as explicit hooks
//! (`<span class="papyrion-math-inline">` / `<div class="papyrion-math-block">`)
//! for downstream rendering, headings receive stable slug `id` attributes,
//! code fences render with `language-*` classes, and raw HTML is escaped rather
//! than passed through blindly.

use std::collections::HashMap;

use papyrion_core::DomainError;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

fn escape_html(input: &str) -> String {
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

fn sanitize_url(url: &str) -> String {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:text/html")
    {
        "#".to_string()
    } else {
        trimmed.to_string()
    }
}

fn slugify(text: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' {
            slug.push(ch);
            last_dash = false;
        } else if (ch.is_whitespace() || ch == '-') && !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "section".to_string()
    } else {
        slug
    }
}

fn heading_level_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn unique_slug(base: String, used: &mut HashMap<String, usize>) -> String {
    let count = used.entry(base.clone()).or_insert(0);
    *count += 1;
    if *count == 1 {
        base
    } else {
        format!("{base}-{}", *count)
    }
}

fn collect_heading_text(events: &[Event<'_>], start_index: usize) -> String {
    let mut text = String::new();
    for event in events.iter().skip(start_index + 1) {
        match event {
            Event::End(TagEnd::Heading(_)) => break,
            Event::Text(t) | Event::Code(t) | Event::InlineMath(t) => text.push_str(t),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {}
        }
    }
    text
}

fn code_language(info: &str) -> Option<String> {
    let first = info.split_whitespace().next()?;
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

fn alignment_style(alignment: Option<&Alignment>) -> &'static str {
    match alignment {
        Some(Alignment::Left) => " style=\"text-align: left\"",
        Some(Alignment::Center) => " style=\"text-align: center\"",
        Some(Alignment::Right) => " style=\"text-align: right\"",
        _ => "",
    }
}

/// Renders a Markdown body (without frontmatter) into HTML.
pub fn render_markdown_html(markdown_body: &str) -> Result<String, DomainError> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH;

    let events: Vec<Event<'_>> = Parser::new_ext(markdown_body, options).collect();
    let mut out = String::with_capacity(markdown_body.len() + markdown_body.len() / 2 + 64);
    let mut heading_slugs: HashMap<String, usize> = HashMap::new();
    let mut table_alignments: Vec<Alignment> = Vec::new();
    let mut table_cell_index = 0usize;
    let mut in_table_head = false;
    let mut image_depth = 0usize;
    let mut image_title: Option<String> = None;

    for (index, event) in events.iter().enumerate() {
        match event {
            Event::Start(tag) => {
                if image_depth > 0 {
                    if let Tag::Image { .. } = tag {
                        image_depth += 1;
                    }
                    continue;
                }
                match tag {
                    Tag::Paragraph => out.push_str("<p>"),
                    Tag::Heading { level, id, .. } => {
                        let level_num = heading_level_number(*level);
                        let heading_text = collect_heading_text(&events, index);
                        let base = match id {
                            Some(existing) if !existing.trim().is_empty() => {
                                slugify(existing.as_ref())
                            }
                            _ => slugify(&heading_text),
                        };
                        let slug = unique_slug(base, &mut heading_slugs);
                        out.push_str("<h");
                        out.push_str(&level_num.to_string());
                        out.push_str(" id=\"");
                        out.push_str(&escape_html(&slug));
                        out.push_str("\">");
                    }
                    Tag::BlockQuote(_) => out.push_str("<blockquote>\n"),
                    Tag::CodeBlock(kind) => {
                        let language = match kind {
                            CodeBlockKind::Fenced(info) => code_language(info.as_ref()),
                            CodeBlockKind::Indented => None,
                        };
                        out.push_str("<pre><code");
                        if let Some(lang) = language {
                            out.push_str(" class=\"language-");
                            out.push_str(&escape_html(&lang));
                            out.push('"');
                        }
                        out.push('>');
                    }
                    Tag::HtmlBlock => {}
                    Tag::List(Some(start)) => {
                        if *start == 1 {
                            out.push_str("<ol>\n");
                        } else {
                            out.push_str(&format!("<ol start=\"{start}\">\n"));
                        }
                    }
                    Tag::List(None) => out.push_str("<ul>\n"),
                    Tag::Item => out.push_str("<li>"),
                    Tag::FootnoteDefinition(label) => {
                        out.push_str("<div class=\"footnote\" id=\"fn-");
                        out.push_str(&escape_html(label.as_ref()));
                        out.push_str("\">");
                    }
                    Tag::DefinitionList => out.push_str("<dl>\n"),
                    Tag::DefinitionListTitle => out.push_str("<dt>"),
                    Tag::DefinitionListDefinition => out.push_str("<dd>"),
                    Tag::Table(alignments) => {
                        table_alignments = alignments.clone();
                        table_cell_index = 0;
                        out.push_str("<table>\n");
                    }
                    Tag::TableHead => {
                        in_table_head = true;
                        table_cell_index = 0;
                        out.push_str("<thead><tr>");
                    }
                    Tag::TableRow => {
                        table_cell_index = 0;
                        out.push_str("<tr>");
                    }
                    Tag::TableCell => {
                        if in_table_head {
                            out.push_str("<th");
                        } else {
                            out.push_str("<td");
                        }
                        out.push_str(alignment_style(table_alignments.get(table_cell_index)));
                        out.push('>');
                    }
                    Tag::Emphasis => out.push_str("<em>"),
                    Tag::Strong => out.push_str("<strong>"),
                    Tag::Strikethrough => out.push_str("<del>"),
                    Tag::Superscript => out.push_str("<sup>"),
                    Tag::Subscript => out.push_str("<sub>"),
                    Tag::Link {
                        dest_url, title, ..
                    } => {
                        out.push_str("<a href=\"");
                        out.push_str(&escape_html(&sanitize_url(dest_url.as_ref())));
                        out.push('"');
                        if !title.is_empty() {
                            out.push_str(" title=\"");
                            out.push_str(&escape_html(title.as_ref()));
                            out.push('"');
                        }
                        out.push('>');
                    }
                    Tag::Image {
                        dest_url, title, ..
                    } => {
                        image_depth = 1;
                        image_title = if title.is_empty() {
                            None
                        } else {
                            Some(title.to_string())
                        };
                        out.push_str("<img src=\"");
                        out.push_str(&escape_html(&sanitize_url(dest_url.as_ref())));
                        out.push_str("\" alt=\"");
                        // Closed on End(Image).
                    }
                    Tag::MetadataBlock(_) => {}
                }
            }
            Event::End(tag_end) => {
                if image_depth > 0 {
                    if let TagEnd::Image = tag_end {
                        image_depth -= 1;
                        if image_depth == 0 {
                            out.push('"');
                            if let Some(title) = image_title.take() {
                                out.push_str(" title=\"");
                                out.push_str(&escape_html(&title));
                                out.push('"');
                            }
                            out.push_str(" />");
                        }
                    }
                    continue;
                }
                match tag_end {
                    TagEnd::Paragraph => out.push_str("</p>\n"),
                    TagEnd::Heading(level) => {
                        out.push_str("</h");
                        out.push_str(&heading_level_number(*level).to_string());
                        out.push_str(">\n");
                    }
                    TagEnd::BlockQuote(_) => out.push_str("</blockquote>\n"),
                    TagEnd::CodeBlock => out.push_str("</code></pre>\n"),
                    TagEnd::HtmlBlock => {}
                    TagEnd::List(ordered) => {
                        if *ordered {
                            out.push_str("</ol>\n");
                        } else {
                            out.push_str("</ul>\n");
                        }
                    }
                    TagEnd::Item => out.push_str("</li>\n"),
                    TagEnd::FootnoteDefinition => out.push_str("</div>\n"),
                    TagEnd::DefinitionList => out.push_str("</dl>\n"),
                    TagEnd::DefinitionListTitle => out.push_str("</dt>\n"),
                    TagEnd::DefinitionListDefinition => out.push_str("</dd>\n"),
                    TagEnd::Table => out.push_str("</tbody></table>\n"),
                    TagEnd::TableHead => {
                        out.push_str("</tr></thead><tbody>\n");
                        in_table_head = false;
                    }
                    TagEnd::TableRow => out.push_str("</tr>\n"),
                    TagEnd::TableCell => {
                        if in_table_head {
                            out.push_str("</th>");
                        } else {
                            out.push_str("</td>");
                        }
                        table_cell_index += 1;
                    }
                    TagEnd::Emphasis => out.push_str("</em>"),
                    TagEnd::Strong => out.push_str("</strong>"),
                    TagEnd::Strikethrough => out.push_str("</del>"),
                    TagEnd::Superscript => out.push_str("</sup>"),
                    TagEnd::Subscript => out.push_str("</sub>"),
                    TagEnd::Link => out.push_str("</a>"),
                    TagEnd::Image => {}
                    TagEnd::MetadataBlock(_) => {}
                }
            }
            Event::Text(text) => {
                out.push_str(&escape_html(text.as_ref()));
            }
            Event::Code(code) => {
                if image_depth == 0 {
                    out.push_str("<code>");
                    out.push_str(&escape_html(code.as_ref()));
                    out.push_str("</code>");
                } else {
                    out.push_str(&escape_html(code.as_ref()));
                }
            }
            Event::InlineMath(math) => {
                if image_depth == 0 {
                    out.push_str("<span class=\"papyrion-math-inline\">");
                    out.push_str(&escape_html(math.as_ref()));
                    out.push_str("</span>");
                }
            }
            Event::DisplayMath(math) => {
                if image_depth == 0 {
                    out.push_str("<div class=\"papyrion-math-block\">");
                    out.push_str(&escape_html(math.as_ref()));
                    out.push_str("</div>\n");
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if image_depth == 0 {
                    out.push_str(&escape_html(html.as_ref()));
                }
            }
            Event::FootnoteReference(label) => {
                if image_depth == 0 {
                    let escaped = escape_html(label.as_ref());
                    out.push_str("<sup id=\"fnref-");
                    out.push_str(&escaped);
                    out.push_str("\"><a href=\"#fn-");
                    out.push_str(&escaped);
                    out.push_str("\">[^");
                    out.push_str(&escaped);
                    out.push_str("]</a></sup>");
                }
            }
            Event::SoftBreak => {
                if image_depth == 0 {
                    out.push('\n');
                }
            }
            Event::HardBreak => {
                if image_depth == 0 {
                    out.push_str("<br />\n");
                }
            }
            Event::Rule => {
                if image_depth == 0 {
                    out.push_str("<hr />\n");
                }
            }
            Event::TaskListMarker(checked) => {
                if image_depth == 0 {
                    out.push_str("<input type=\"checkbox\" disabled");
                    if *checked {
                        out.push_str(" checked");
                    }
                    out.push_str(" />");
                }
            }
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::render_markdown_html;

    #[test]
    fn renders_math_headings_and_code() {
        let md = "# Hello World\n\nInline $a^2 + b^2$ math.\n\n$$\n\\int_0^1 x dx\n$$\n\n```rust\nfn main() {}\n```\n";
        let html = render_markdown_html(md).expect("render html");
        assert!(html.contains("<h1 id=\"hello-world\">Hello World</h1>"));
        assert!(html.contains("<span class=\"papyrion-math-inline\">a^2 + b^2</span>"));
        assert!(html.contains("<div class=\"papyrion-math-block\">"));
        assert!(html.contains("\\int_0^1 x dx"));
        assert!(html.contains("<pre><code class=\"language-rust\">"));
        assert!(html.contains("fn main() {}"));
    }

    #[test]
    fn escapes_raw_html_and_dangerous_urls() {
        let md = "<script>alert(1)</script>\n\n[x](javascript:alert(1))";
        let html = render_markdown_html(md).expect("render html");
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("href=\"javascript:"));
    }
}

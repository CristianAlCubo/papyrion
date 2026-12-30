//! `papyrion-markdown` — Round-trip YAML frontmatter, Markdown parsing, link
//! resolution/rewriting, and HTML rendering.
//!
//! This crate owns all Markdown/YAML business logic used by storage, export,
//! sync, and the desktop shell.

pub mod frontmatter;
pub mod html;
pub mod links;
pub mod parser;

pub use frontmatter::{
    parse_document_metadata, patch_frontmatter, split_frontmatter, FrontmatterSplit,
};
pub use html::render_markdown_html;
pub use links::{
    convert_wikilinks_to_relative_links, extract_and_resolve_links, rewrite_links_on_move,
    CatalogEntry, LinkCatalog, ResolvedLink,
};
pub use parser::{
    extract_headings, extract_links, extract_math, extract_plain_text, ExtractedLink, Heading,
    MathSpan,
};

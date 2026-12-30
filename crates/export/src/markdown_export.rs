//! Markdown export: single-file and self-contained asset bundle modes.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use papyrion_core::{DomainError, ExportFormat, ExportRequest, ExportResult, RelPath};
use papyrion_markdown::{convert_wikilinks_to_relative_links, extract_links, split_frontmatter};
use papyrion_storage::{atomic_write_bytes, LocalStorageBackend};

use crate::util::{build_link_catalog, is_external_or_special, resolve_local_file, AssetNamer};
use crate::zip_export::atomic_write_zip;

fn looks_like_local_reference(target: &str) -> bool {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return false;
    }
    if trimmed.starts_with("papyrion-asset://") {
        return true;
    }
    !is_external_or_special(trimmed)
}

struct BundleState<'a> {
    store: &'a LocalStorageBackend,
    doc_rel: &'a RelPath,
    namer: AssetNamer,
    staged: Vec<(String, Vec<u8>)>,
    staged_sources: HashSet<String>,
    warnings: &'a mut Vec<String>,
}

impl BundleState<'_> {
    /// Returns the bundled filename for a local asset, staging its bytes.
    fn bundle(&mut self, source: &RelPath) -> Result<String, DomainError> {
        let key = source.as_str().to_string();
        if self.staged_sources.contains(&key) {
            return Ok(self.namer.bundled_name(&key));
        }
        let path = self.store.resolve_safe_path(source)?;
        let bytes = fs::read(&path)
            .map_err(|e| DomainError::io(format!("read asset {}", path.display()), e))?;
        let name = self.namer.bundled_name(&key);
        self.staged.push((name.clone(), bytes));
        self.staged_sources.insert(key);
        Ok(name)
    }
}

fn rebuild_markdown_link(raw_text: &str, new_dest: &str) -> String {
    let Some(bracket) = raw_text.find("](") else {
        return raw_text.to_string();
    };
    let inside_start = bracket + 1;
    if !raw_text.ends_with(')') || inside_start + 1 > raw_text.len() - 1 {
        return raw_text.to_string();
    }
    let prefix = &raw_text[..=inside_start];
    let inner = &raw_text[inside_start + 1..raw_text.len() - 1];
    let trimmed = inner.trim();
    let suffix = if let Some(rest) = trimmed.strip_prefix('<') {
        match rest.find('>') {
            Some(pos) => trimmed[pos + 2..].to_string(),
            None => String::new(),
        }
    } else {
        let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
        trimmed[end..].to_string()
    };
    format!("{prefix}{new_dest}{suffix})")
}

fn rewrite_body_links(state: &mut BundleState<'_>, body: &str) -> Result<String, DomainError> {
    let links = extract_links(body);
    let mut out = String::with_capacity(body.len() + 64);
    let mut copy_from = 0usize;
    let mut search_from = 0usize;

    for link in links {
        let Some(rel_pos) = body[search_from..].find(&link.raw_text) else {
            continue;
        };
        let start = search_from + rel_pos;
        let end = start + link.raw_text.len();
        search_from = end;

        let replacement = if link.is_wikilink {
            // Only embeds or links to non-markdown assets need bundling.
            let resolved = resolve_local_file(state.store, state.doc_rel, &link.target);
            match resolved {
                Some(rel) => {
                    if rel.is_markdown() {
                        None
                    } else {
                        let name = state.bundle(&rel)?;
                        let display = link.alias.clone().unwrap_or_else(|| rel.stem().to_string());
                        let display = display.replace('[', "\\[").replace(']', "\\]");
                        if link.is_embed {
                            Some(format!("![{display}](./assets/{name})"))
                        } else {
                            Some(format!("[{display}](./assets/{name})"))
                        }
                    }
                }
                None => {
                    if looks_like_local_reference(&link.target) {
                        state.warnings.push(format!(
                            "Missing local asset referenced from {}: {}",
                            state.doc_rel, link.target
                        ));
                    }
                    None
                }
            }
        } else {
            let target = link.target.clone();
            if !looks_like_local_reference(&target) {
                None
            } else {
                match resolve_local_file(state.store, state.doc_rel, &target) {
                    Some(rel) => {
                        if rel.is_markdown() {
                            None
                        } else {
                            let name = state.bundle(&rel)?;
                            let new_dest = format!("./assets/{name}");
                            let rebuilt = rebuild_markdown_link(&link.raw_text, &new_dest);
                            if rebuilt == link.raw_text {
                                None
                            } else {
                                Some(rebuilt)
                            }
                        }
                    }
                    None => {
                        state.warnings.push(format!(
                            "Missing local asset referenced from {}: {}",
                            state.doc_rel, target
                        ));
                        None
                    }
                }
            }
        };

        if let Some(replacement) = replacement {
            out.push_str(&body[copy_from..start]);
            out.push_str(&replacement);
            copy_from = end;
        }
    }
    out.push_str(&body[copy_from..]);
    Ok(out)
}

fn split_off_frontmatter(raw: &str) -> (String, String) {
    let split = split_frontmatter(raw);
    let prefix_len = raw.len() - split.body.len();
    let prefix = raw[..prefix_len].to_string();
    (prefix, split.body.to_string())
}

fn document_output_stem(doc_rel: &RelPath) -> String {
    doc_rel.stem().to_string()
}

/// Exports a Markdown document in single-file or bundled mode.
pub(crate) async fn export_markdown(
    store: &LocalStorageBackend,
    request: &ExportRequest,
    warnings: &mut Vec<String>,
) -> Result<ExportResult, DomainError> {
    let doc_path_str = request.doc_path.as_deref().ok_or_else(|| {
        DomainError::Export("docPath is required for Markdown export".to_string())
    })?;
    let doc_rel = RelPath::parse(doc_path_str)?;
    let payload = store.read_document(&doc_rel)?;
    let options = request.markdown.clone().unwrap_or_default();

    let mut content = payload.raw_content.clone();
    if options.convert_wikilinks {
        let catalog = build_link_catalog(store);
        let (converted, _changed) =
            convert_wikilinks_to_relative_links(&content, doc_rel.as_str(), &catalog);
        content = converted;
    }

    let output_path = PathBuf::from(&request.output_path);

    if !options.bundle_assets {
        atomic_write_bytes(&output_path, content.as_bytes())?;
        return Ok(ExportResult {
            output_path: request.output_path.clone(),
            format: ExportFormat::Markdown,
            bytes_written: content.len() as u64,
            warnings: std::mem::take(warnings),
            fallback_print_html_path: None,
        });
    }

    let (prefix, body) = split_off_frontmatter(&content);
    let mut state = BundleState {
        store,
        doc_rel: &doc_rel,
        namer: AssetNamer::default(),
        staged: Vec::new(),
        staged_sources: HashSet::new(),
        warnings,
    };
    let rewritten_body = rewrite_body_links(&mut state, &body)?;
    let final_md = format!("{prefix}{rewritten_body}");
    let doc_name = format!("{}.md", document_output_stem(&doc_rel));
    let mut staged = std::mem::take(&mut state.staged);

    let is_zip = request.output_path.to_ascii_lowercase().ends_with(".zip");
    let bytes_written = if is_zip {
        let doc_bytes = final_md.clone().into_bytes();
        let assets = std::mem::take(&mut staged);
        atomic_write_zip(&output_path, move |zip| {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file(doc_name.as_str(), options)
                .map_err(|e| DomainError::Export(format!("write zip doc entry: {e}")))?;
            use std::io::Write as _;
            zip.write_all(&doc_bytes)
                .map_err(|e| DomainError::Export(format!("write zip doc data: {e}")))?;
            for (name, data) in assets {
                let entry = format!("assets/{name}");
                zip.start_file(entry.as_str(), options)
                    .map_err(|e| DomainError::Export(format!("write zip asset entry: {e}")))?;
                zip.write_all(&data)
                    .map_err(|e| DomainError::Export(format!("write zip asset data: {e}")))?;
            }
            Ok(())
        })?
    } else {
        fs::create_dir_all(&output_path).map_err(|e| {
            DomainError::io(format!("create output dir {}", output_path.display()), e)
        })?;
        let doc_file = output_path.join(&doc_name);
        let assets_dir = output_path.join("assets");
        if !staged.is_empty() {
            fs::create_dir_all(&assets_dir).map_err(|e| {
                DomainError::io(format!("create assets dir {}", assets_dir.display()), e)
            })?;
        }
        atomic_write_bytes(&doc_file, final_md.as_bytes())?;
        let mut total = final_md.len() as u64;
        for (name, data) in &staged {
            let asset_path = assets_dir.join(name);
            atomic_write_bytes(&asset_path, data)?;
            total += data.len() as u64;
        }
        total
    };

    Ok(ExportResult {
        output_path: request.output_path.clone(),
        format: ExportFormat::Markdown,
        bytes_written,
        warnings: std::mem::take(warnings),
        fallback_print_html_path: None,
    })
}

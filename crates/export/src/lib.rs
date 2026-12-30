//! `papyrion-export` — portable exports (Markdown, HTML, PDF, Project ZIP).
//!
//! Every export writes atomically and is 100% offline/portable: exported HTML
//! bundles its CSS, fonts, KaTeX math renderer, syntax highlighting, and media
//! assets locally with zero external CDN dependencies.

use std::fs;
use std::path::PathBuf;

use papyrion_core::RelPath;
use papyrion_storage::{atomic_write_bytes, LocalStorageBackend};

pub mod excalidraw_svg;
pub mod html_export;
pub mod markdown_export;
pub mod pdf_export;
pub mod zip_export;

mod util;

pub use excalidraw_svg::{count_excalidraw_elements, render_excalidraw_svg};
pub use html_export::{build_html_document, BuiltHtmlDocument, HtmlBuildOptions};
pub use papyrion_core::{
    DomainError, ExportFormat, ExportRequest, ExportResult, HtmlExportOptions,
    MarkdownExportOptions, PageOrientation, PaperSize, PdfLayoutOptions, ProjectZipOptions,
};
pub use pdf_export::{
    detect_chromium_executable, print_html_sibling_path, ChromiumPdfEngine, PdfEngine,
};

/// Exports an artifact using the default engines (headless Chromium for PDF,
/// with graceful ready-to-print HTML fallback when no browser is available).
pub async fn export_artifact(
    store: &LocalStorageBackend,
    request: ExportRequest,
) -> Result<ExportResult, DomainError> {
    let mut warnings: Vec<String> = Vec::new();
    match request.format {
        ExportFormat::Markdown => {
            markdown_export::export_markdown(store, &request, &mut warnings).await
        }
        ExportFormat::Html => html_export::export_html(store, &request, &mut warnings).await,
        ExportFormat::ProjectZip => {
            zip_export::export_project_zip(store, &request, &mut warnings).await
        }
        ExportFormat::Pdf => {
            let engine = ChromiumPdfEngine::auto();
            if engine.executable().is_none() {
                export_pdf_fallback(store, &request)
            } else {
                export_pdf_with_engine(store, &request, &engine).await
            }
        }
    }
}

/// Exports an artifact using a caller-supplied PDF engine (used for
/// deterministic PDF tests with a mock engine).
pub async fn export_artifact_with_pdf_engine(
    store: &LocalStorageBackend,
    request: ExportRequest,
    engine: &dyn PdfEngine,
) -> Result<ExportResult, DomainError> {
    if request.format != ExportFormat::Pdf {
        return export_artifact(store, request).await;
    }
    export_pdf_with_engine(store, &request, engine).await
}

async fn export_pdf_with_engine(
    store: &LocalStorageBackend,
    request: &ExportRequest,
    engine: &dyn PdfEngine,
) -> Result<ExportResult, DomainError> {
    let doc_path_str = request
        .doc_path
        .as_deref()
        .ok_or_else(|| DomainError::Export("docPath is required for PDF export".to_string()))?;
    let doc_rel = RelPath::parse(doc_path_str)?;
    let layout = request.pdf.clone().unwrap_or_default();
    let build_options = HtmlBuildOptions::print(layout.clone());
    let built = build_html_document(store, &doc_rel, &build_options, None)?;

    let temp_dir = tempfile::Builder::new()
        .prefix("papyrion-print-")
        .tempdir_in(std::env::temp_dir())
        .map_err(|e| DomainError::io("create print HTML temp dir", e))?;
    let html_path = temp_dir.path().join("document.print.html");
    fs::write(&html_path, built.html.as_bytes())
        .map_err(|e| DomainError::io(format!("write print HTML {}", html_path.display()), e))?;

    let output_pdf_path = PathBuf::from(&request.output_path);
    engine
        .render_html_to_pdf(&html_path, &output_pdf_path, &layout)
        .await?;
    let bytes_written = fs::metadata(&output_pdf_path).map(|m| m.len()).unwrap_or(0);
    let mut warnings = built.warnings;
    warnings.shrink_to_fit();
    Ok(ExportResult {
        output_path: request.output_path.clone(),
        format: ExportFormat::Pdf,
        bytes_written,
        warnings,
        fallback_print_html_path: None,
    })
}

fn export_pdf_fallback(
    store: &LocalStorageBackend,
    request: &ExportRequest,
) -> Result<ExportResult, DomainError> {
    let doc_path_str = request
        .doc_path
        .as_deref()
        .ok_or_else(|| DomainError::Export("docPath is required for PDF export".to_string()))?;
    let doc_rel = RelPath::parse(doc_path_str)?;
    let layout = request.pdf.clone().unwrap_or_default();
    let build_options = HtmlBuildOptions::print(layout);
    let built = build_html_document(store, &doc_rel, &build_options, None)?;

    let output_pdf_path = PathBuf::from(&request.output_path);
    let fallback_path = print_html_sibling_path(&output_pdf_path);
    atomic_write_bytes(&fallback_path, built.html.as_bytes())?;
    let mut warnings = built.warnings;
    warnings.push(format!(
        "Headless PDF browser not found. Ready-to-print HTML was written to {}",
        fallback_path.display()
    ));
    Ok(ExportResult {
        output_path: request.output_path.clone(),
        format: ExportFormat::Pdf,
        bytes_written: built.html.len() as u64,
        warnings,
        fallback_print_html_path: Some(fallback_path.to_string_lossy().to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_fallback_writes_ready_to_print_html() {
        let dir = tempfile::TempDir::new().unwrap();
        let store =
            LocalStorageBackend::create_project(&dir.path().join("project"), "Fallback").unwrap();
        let rel = RelPath::parse("Notes/Test.md").unwrap();
        store
            .write_document(&rel, "# Fallback Test\n\nHello", None)
            .unwrap();
        let out_pdf = dir.path().join("out/report.pdf");
        let request = ExportRequest {
            project_id: store.config().id.clone(),
            doc_path: Some("Notes/Test.md".to_string()),
            format: ExportFormat::Pdf,
            output_path: out_pdf.to_string_lossy().to_string(),
            pdf: Some(PdfLayoutOptions::default()),
            html: None,
            markdown: None,
            project_zip: None,
        };
        let result = export_pdf_fallback(&store, &request).unwrap();
        assert_eq!(result.format, ExportFormat::Pdf);
        let fallback = result
            .fallback_print_html_path
            .expect("fallback path populated");
        assert!(fallback.ends_with("report.pdf.print.html"));
        let html = std::fs::read_to_string(&fallback).unwrap();
        assert!(html.contains("@page {"));
        assert!(html.contains("size: A4 portrait;"));
        assert!(html.contains("margin: 20mm 20mm 20mm 20mm;"));
        assert!(result
            .warnings
            .iter()
            .any(|w| w.contains("Headless PDF browser not found")));
        assert!(!out_pdf.exists());
    }
}

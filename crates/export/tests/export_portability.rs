//! Phase 09 portability tests for `papyrion-export`.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use papyrion_core::{
    DomainError, ExportFormat, ExportRequest, HtmlExportOptions, MarkdownExportOptions,
    PageOrientation, PaperSize, PdfLayoutOptions, ProjectZipOptions,
};
use papyrion_export::{
    detect_chromium_executable, export_artifact, export_artifact_with_pdf_engine,
    ChromiumPdfEngine, PdfEngine,
};
use papyrion_markdown::extract_links;
use papyrion_storage::{sha256_file, LocalStorageBackend};
use tempfile::TempDir;

const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

const BOARD_JSON: &str = r##"{
  "type": "excalidraw",
  "version": 2,
  "source": "https://excalidraw.com",
  "elements": [
    {"type":"rectangle","x":40,"y":40,"width":180,"height":90,"strokeColor":"#1e1e1e","backgroundColor":"#a5d8ff","strokeWidth":2,"opacity":100},
    {"type":"ellipse","x":270,"y":40,"width":120,"height":80,"strokeColor":"#e03131","backgroundColor":"transparent"},
    {"type":"diamond","x":40,"y":170,"width":110,"height":80,"strokeColor":"#2f9e44","backgroundColor":"#b2f2bb"},
    {"type":"line","x":180,"y":190,"points":[[0,0],[90,20],[150,0]],"strokeColor":"#1971c2"},
    {"type":"arrow","x":250,"y":210,"points":[[0,0],[100,25]],"strokeColor":"#f08c00"},
    {"type":"freedraw","x":380,"y":160,"points":[[0,0],[12,10],[28,4],[40,16]],"strokeColor":"#9c36b5"},
    {"type":"text","x":50,"y":280,"width":220,"height":26,"text":"Flow Board","fontSize":22,"strokeColor":"#1e1e1e"}
  ],
  "appState": {"viewBackgroundColor": "#FAF7F0"},
  "files": {}
}"##;

fn tiny_png() -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(PNG_BASE64)
        .expect("valid base64 fixture")
}

fn write_doc(store: &LocalStorageBackend, path: &str, content: &str) {
    let rel = papyrion_core::RelPath::parse(path).expect("valid doc path");
    store
        .write_document(&rel, content, None)
        .expect("write document");
}

fn write_asset(store: &LocalStorageBackend, path: &str, bytes: &[u8]) {
    let rel = papyrion_core::RelPath::parse(path).expect("valid asset path");
    store.write_binary(&rel, bytes, None).expect("write asset");
}

fn write_board(store: &LocalStorageBackend, path: &str) {
    let rel = papyrion_core::RelPath::parse(path).expect("valid board path");
    store
        .write_board(&rel, BOARD_JSON, None)
        .expect("write board");
}

fn base_request(project_id: &str, format: ExportFormat, output_path: &Path) -> ExportRequest {
    ExportRequest {
        project_id: project_id.to_string(),
        doc_path: None,
        format,
        output_path: output_path.to_string_lossy().to_string(),
        pdf: None,
        html: None,
        markdown: None,
        project_zip: None,
    }
}

fn extract_zip(zip_path: &Path, dest: &Path) -> HashSet<String> {
    let file = File::open(zip_path).expect("open zip");
    let mut archive = zip::ZipArchive::new(file).expect("read zip archive");
    let mut names = HashSet::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).expect("zip entry");
        let name = entry.name().to_string();
        assert!(
            !name.contains('\\'),
            "ZIP entry must use forward slashes: {name}"
        );
        assert!(
            !name.split('/').any(|seg| seg == ".."),
            "ZIP entry must not traverse: {name}"
        );
        names.insert(name.clone());
        let out_path = dest.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).expect("create extracted dir");
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).expect("create extracted parent");
            }
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).expect("read zip entry");
            let mut out = File::create(&out_path).expect("create extracted file");
            out.write_all(&buf).expect("write extracted file");
        }
    }
    names
}

fn resolve_link_in_tree(md_rel: &str, target: &str) -> Option<PathBuf> {
    let parent = md_rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    let joined = if parent.is_empty() {
        target.to_string()
    } else {
        format!("{parent}/{target}")
    };
    let joined = joined.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for segment in joined.split('/') {
        match segment {
            "" | "." => continue,
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(PathBuf::from(parts.join("/")))
    }
}

// ---------------------------------------------------------------------------
// 1. Markdown export tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn markdown_export_bundle_single_file_and_zip() {
    let dir = TempDir::new().expect("tempdir");
    let project_root = dir.path().join("project");
    let store = LocalStorageBackend::create_project(&project_root, "Markdown Export")
        .expect("create project");
    let png = tiny_png();
    let video = b"fake-mp4-video-bytes".to_vec();
    let pdf = b"%PDF-1.4 fake attachment".to_vec();

    write_asset(&store, "Assets/Images/chart.png", &png);
    write_asset(&store, "Assets/Videos/demo.mp4", &video);
    write_asset(&store, "Assets/Attachments/spec.pdf", &pdf);
    write_board(&store, "Boards/Design.excalidraw");
    write_doc(&store, "Notes/Other.md", "# Other\n\nLinked note.\n");
    write_doc(
        &store,
        "Notes/Guide.md",
        "---\ntitle: Guide\ntags:\n  - architecture\nstatus: draft\n---\n\n# Guide\n\n![Chart](../Assets/Images/chart.png)\n\n![Video Demo](../Assets/Videos/demo.mp4)\n\n![[Boards/Design.excalidraw]]\n\nSee [[Other|the other note]].\n\n[Spec sheet](../Assets/Attachments/spec.pdf)\n",
    );
    let project_id = store.config().id.clone();

    // Bundle mode into an output directory.
    let bundle_dir = dir.path().join("bundle");
    let mut request = base_request(&project_id, ExportFormat::Markdown, &bundle_dir);
    request.doc_path = Some("Notes/Guide.md".to_string());
    request.markdown = Some(MarkdownExportOptions {
        bundle_assets: true,
        convert_wikilinks: true,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("bundle export");
    assert_eq!(result.format, ExportFormat::Markdown);
    assert!(
        result.warnings.is_empty(),
        "unexpected warnings: {:?}",
        result.warnings
    );
    assert!(result.bytes_written > 0);

    let exported_md = std::fs::read_to_string(bundle_dir.join("Guide.md")).expect("read md");
    assert!(exported_md.contains("title: Guide"));
    assert!(exported_md.contains("![Chart](./assets/chart.png)"));
    assert!(exported_md.contains("./assets/demo.mp4"));
    assert!(exported_md.contains("./assets/Design.excalidraw"));
    assert!(exported_md.contains("./assets/spec.pdf"));
    assert!(exported_md.contains("[the other note](./Other.md)"));
    assert!(!exported_md.contains("![["));
    assert!(!exported_md.contains("[[Other"));

    assert_eq!(
        std::fs::read(bundle_dir.join("assets/chart.png")).expect("chart asset"),
        png
    );
    assert_eq!(
        std::fs::read(bundle_dir.join("assets/demo.mp4")).expect("video asset"),
        video
    );
    assert_eq!(
        std::fs::read(bundle_dir.join("assets/Design.excalidraw")).expect("board asset"),
        BOARD_JSON.as_bytes()
    );
    assert_eq!(
        std::fs::read(bundle_dir.join("assets/spec.pdf")).expect("attachment asset"),
        pdf
    );

    // Single-file export.
    let single_path = dir.path().join("single.md");
    let mut request = base_request(&project_id, ExportFormat::Markdown, &single_path);
    request.doc_path = Some("Notes/Guide.md".to_string());
    request.markdown = Some(MarkdownExportOptions {
        bundle_assets: false,
        convert_wikilinks: true,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("single export");
    assert!(!result.warnings.iter().any(|w| w.contains("Missing")));
    let single = std::fs::read_to_string(&single_path).expect("read single md");
    assert!(single.contains("../Assets/Images/chart.png"));
    assert!(single.contains("[the other note](./Other.md)"));
    assert!(single.contains("title: Guide"));
    assert!(!single.contains("[[Other"));

    // ZIP bundle variant.
    let zip_path = dir.path().join("bundle.zip");
    let mut request = base_request(&project_id, ExportFormat::Markdown, &zip_path);
    request.doc_path = Some("Notes/Guide.md".to_string());
    request.markdown = Some(MarkdownExportOptions {
        bundle_assets: true,
        convert_wikilinks: true,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("zip bundle export");
    assert_eq!(result.format, ExportFormat::Markdown);
    let extracted = dir.path().join("bundle_extracted");
    let names = extract_zip(&zip_path, &extracted);
    assert!(names.contains("Guide.md"));
    assert!(names.contains("assets/chart.png"));
    assert!(names.contains("assets/demo.mp4"));
    assert!(names.contains("assets/Design.excalidraw"));
    assert!(names.contains("assets/spec.pdf"));
    let md = std::fs::read_to_string(extracted.join("Guide.md")).expect("read zip md");
    assert!(md.contains("./assets/chart.png"));
    assert_eq!(
        std::fs::read(extracted.join("assets/chart.png")).expect("zip chart"),
        png
    );
}

#[tokio::test]
async fn markdown_export_warns_on_missing_assets_and_deduplicates_names() {
    let dir = TempDir::new().expect("tempdir");
    let store = LocalStorageBackend::create_project(&dir.path().join("project"), "Warnings")
        .expect("create project");
    let logo_a = b"logo-from-images".to_vec();
    let logo_b = b"logo-from-attachments".to_vec();
    write_asset(&store, "Assets/Images/logo.png", &logo_a);
    write_asset(&store, "Assets/Attachments/logo.png", &logo_b);
    write_doc(
        &store,
        "Notes/Collide.md",
        "# Collide\n\n![A](../Assets/Images/logo.png)\n\n[B](../Assets/Attachments/logo.png)\n\n![Ghost](../Assets/Images/ghost.png)\n",
    );
    let project_id = store.config().id.clone();
    let out_dir = dir.path().join("out");
    let mut request = base_request(&project_id, ExportFormat::Markdown, &out_dir);
    request.doc_path = Some("Notes/Collide.md".to_string());
    request.markdown = Some(MarkdownExportOptions {
        bundle_assets: true,
        convert_wikilinks: false,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("export with missing asset should still succeed");
    assert!(
        result.warnings.iter().any(|w| w.contains("ghost.png")),
        "expected missing asset warning, got {:?}",
        result.warnings
    );
    let md = std::fs::read_to_string(out_dir.join("Collide.md")).expect("read md");
    assert!(md.contains("./assets/logo.png"));
    assert!(md.contains("./assets/logo-1.png"));
    assert_eq!(
        std::fs::read(out_dir.join("assets/logo.png")).expect("logo"),
        logo_a
    );
    assert_eq!(
        std::fs::read(out_dir.join("assets/logo-1.png")).expect("logo-1"),
        logo_b
    );

    // Failed export preserves an existing output file.
    let existing = dir.path().join("keep.md");
    std::fs::write(&existing, b"previous-good-content").expect("seed existing");
    let mut bad = base_request(&project_id, ExportFormat::Markdown, &existing);
    bad.doc_path = Some("Notes/Does-Not-Exist.md".to_string());
    bad.markdown = Some(MarkdownExportOptions {
        bundle_assets: false,
        convert_wikilinks: false,
    });
    assert!(export_artifact(&store, bad).await.is_err());
    assert_eq!(
        std::fs::read(&existing).expect("existing output intact"),
        b"previous-good-content"
    );
}

// ---------------------------------------------------------------------------
// 2. HTML export tests
// ---------------------------------------------------------------------------

fn seed_html_project(root: &Path) -> (LocalStorageBackend, String) {
    let store = LocalStorageBackend::create_project(root, "HTML Export").expect("create project");
    let project_id = store.config().id.clone();
    let png = tiny_png();
    write_asset(&store, "Assets/Images/chart.png", &png);
    write_asset(&store, "Assets/Videos/demo.mp4", b"fake-video-data");
    write_asset(&store, "Assets/Audio/voice.mp3", b"fake-audio-data");
    write_board(&store, "Boards/Design.excalidraw");
    let markdown = format!(
        "---\ntitle: System Architecture Report\ndescription: A portable HTML export test\ncreated: 2026-12-18\nstatus: final\ntags:\n  - architecture\n  - export\n---\n\n# Architecture Overview\n\nIntro paragraph with inline math $E = mc^2$ and a [safe link](https://example.com/docs).\n\n## Data Flow\n\n| Step | Component | Notes |\n| --- | --- | --- |\n| 1 | Core | Rust crate |\n| 2 | Storage | SQLite cache |\n\n```rust\nfn main() {{\n    // comment\n    let value = 42;\n    println!(\"value = {{}}\", value);\n}}\n```\n\n$$\n\\int_0^1 x^2 \\, dx = \\frac{{1}}{{3}}\n$$\n\n![Chart](../Assets/Images/chart.png)\n\n![[Boards/Design.excalidraw|Board]]\n\n![Protocol Asset](papyrion-asset://localhost/{project_id}/Assets/Images/chart.png)\n\n<script>alert(\"xss\")</script>\n\n[bad](javascript:alert(1))\n\n[Video clip](../Assets/Videos/demo.mp4)\n\n[Audio clip](../Assets/Audio/voice.mp3)\n"
    );
    write_doc(&store, "Guides/Report.md", &markdown);
    (store, project_id)
}

fn assert_no_network_or_protocol_leaks(html: &str) {
    let lower = html.to_ascii_lowercase();
    assert!(!lower.contains("cdn."), "found cdn. reference");
    assert!(!lower.contains("papyrion-asset://"));
    assert!(!lower.contains("http://localhost"));
    assert!(!lower.contains("<script src="));
    assert!(!lower.contains("<link rel=\"stylesheet\""));
    assert!(!lower.contains("<script>alert"));
    assert!(!lower.contains("javascript:alert"));
}

#[tokio::test]
async fn html_export_self_contained_and_asset_linked() {
    let dir = TempDir::new().expect("tempdir");
    let (store, project_id) = seed_html_project(&dir.path().join("project"));

    // Self-contained export.
    let html_path = dir.path().join("out/report.html");
    let mut request = base_request(&project_id, ExportFormat::Html, &html_path);
    request.doc_path = Some("Guides/Report.md".to_string());
    request.html = Some(HtmlExportOptions {
        self_contained: true,
        include_toc: true,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("self-contained html export");
    assert_eq!(result.format, ExportFormat::Html);
    let html = std::fs::read_to_string(&html_path).expect("read html");
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<html lang=\"en\">"));
    assert!(html.contains("<meta charset=\"utf-8\""));
    assert!(html.contains("System Architecture Report"));
    assert!(html.contains("A portable HTML export test"));
    assert!(html.contains("class=\"doc-status\">final<"));
    assert!(html.contains("#architecture"));
    assert!(html.contains("<h1 id=\"architecture-overview\">"));
    assert!(html.contains("<h2 id=\"data-flow\">"));
    assert!(html.contains("<nav class=\"doc-toc\""));
    assert!(html.contains("href=\"#data-flow\""));
    assert!(html.contains("<table>"));
    assert!(html.contains("<th"));
    assert!(html.contains("Storage"));
    // Syntect highlighting.
    assert!(html.contains("class=\"code-block\""));
    assert!(html.contains("data-language=\"rust\""));
    assert!(html.contains("style=\"color:#"));
    // KaTeX offline bundle + math hooks.
    assert!(html.contains("id=\"papyrion-katex-css\""));
    assert!(html.contains("id=\"papyrion-katex-bundle\""));
    assert!(html.contains("data-papyrion-math"));
    assert!(html.contains("math-block"));
    assert!(html.contains("E = mc^2"));
    // Inline Excalidraw SVG with board text.
    assert!(html.contains("<svg"));
    assert!(html.contains("class=\"papyrion-excalidraw-svg\""));
    assert!(html.contains("Flow Board"));
    // Base64 image (chart + protocol asset) and media data URIs.
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("<video"));
    assert!(html.contains("data:video/mp4;base64,"));
    assert!(html.contains("<audio"));
    assert!(html.contains("data:audio/mpeg;base64,"));
    // Sanitization.
    assert!(!html.contains("<script>alert"));
    assert!(!html.contains("onerror="));
    assert!(html.contains("&lt;script&gt;alert"));
    assert_no_network_or_protocol_leaks(&html);

    // Asset-linked folder export.
    let linked_dir = dir.path().join("linked");
    let mut request = base_request(&project_id, ExportFormat::Html, &linked_dir);
    request.doc_path = Some("Guides/Report.md".to_string());
    request.html = Some(HtmlExportOptions {
        self_contained: false,
        include_toc: true,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("asset-linked html export");
    assert_eq!(result.format, ExportFormat::Html);
    let linked_html_path = linked_dir.join("Report.html");
    let linked = std::fs::read_to_string(&linked_html_path).expect("read linked html");
    assert!(linked.contains("src=\"./assets/chart.png\""));
    assert!(linked.contains("<video"));
    assert!(linked.contains("./assets/demo.mp4"));
    assert!(linked.contains("<audio"));
    assert!(linked.contains("./assets/voice.mp3"));
    assert!(linked.contains("<svg"));
    assert!(linked.contains("Flow Board"));
    assert!(!linked.contains("data:image/png;base64,"));
    assert_no_network_or_protocol_leaks(&linked);

    // Every ./assets/... reference in the asset-linked HTML resolves on disk.
    let mut cursor = 0usize;
    let mut asset_refs = 0usize;
    let bytes = linked.as_bytes();
    while let Some(pos) = linked[cursor..].find("./assets/") {
        let start = cursor + pos;
        let mut end = start;
        while end < bytes.len()
            && !matches!(bytes[end], b'"' | b'\'' | b' ' | b')' | b'>' | b'<' | b'\n')
        {
            end += 1;
        }
        let rel = &linked[start + 2..end];
        assert!(
            linked_dir.join(rel).is_file(),
            "relative asset reference missing: {rel}"
        );
        asset_refs += 1;
        cursor = end;
    }
    assert!(asset_refs >= 3, "expected at least 3 asset references");
    assert!(linked_dir.join("assets/chart.png").is_file());
    assert!(linked_dir.join("assets/demo.mp4").is_file());
    assert!(linked_dir.join("assets/voice.mp3").is_file());
}

// ---------------------------------------------------------------------------
// 3. PDF export tests
// ---------------------------------------------------------------------------

struct MockPdfEngine {
    captured_html: Arc<Mutex<Option<String>>>,
    captured_options: Arc<Mutex<Option<PdfLayoutOptions>>>,
}

#[async_trait]
impl PdfEngine for MockPdfEngine {
    async fn render_html_to_pdf(
        &self,
        html_file_path: &Path,
        output_pdf_path: &Path,
        options: &PdfLayoutOptions,
    ) -> Result<(), DomainError> {
        let html = std::fs::read_to_string(html_file_path)
            .map_err(|e| DomainError::io("mock read print html", e))?;
        if let Ok(mut guard) = self.captured_html.lock() {
            *guard = Some(html);
        }
        if let Ok(mut guard) = self.captured_options.lock() {
            *guard = Some(options.clone());
        }
        if let Some(parent) = output_pdf_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DomainError::io("mock mkdir", e))?;
        }
        std::fs::write(
            output_pdf_path,
            b"%PDF-1.4\n% mock pdf output generated by test\n",
        )
        .map_err(|e| DomainError::io("mock write pdf", e))?;
        Ok(())
    }
}

#[tokio::test]
async fn pdf_export_mock_engine_injects_layout_and_media_cards() {
    let dir = TempDir::new().expect("tempdir");
    let store = LocalStorageBackend::create_project(&dir.path().join("project"), "PDF Export")
        .expect("create project");
    let project_id = store.config().id.clone();
    write_asset(&store, "Assets/Videos/demo.mp4", b"fake video bytes");
    write_asset(&store, "Assets/Audio/voice.mp3", b"fake audio bytes");
    write_board(&store, "Boards/Design.excalidraw");
    write_doc(
        &store,
        "Docs/Report.md",
        "# Print Report\n\nVideo [demo clip](../Assets/Videos/demo.mp4)\n\nAudio [voice note](../Assets/Audio/voice.mp3)\n\n[Watch the demo](https://www.youtube.com/watch?v=dQw4w9WgXcQ)\n\n![Diagram](../Boards/Design.excalidraw)\n\n<script>alert(\"xss\")</script>\n\n[bad](javascript:alert(1))\n\nInline $a^2+b^2=c^2$ math.\n",
    );

    let captured_html = Arc::new(Mutex::new(None));
    let captured_options = Arc::new(Mutex::new(None));
    let mock = MockPdfEngine {
        captured_html: Arc::clone(&captured_html),
        captured_options: Arc::clone(&captured_options),
    };

    let layout = PdfLayoutOptions {
        paper_size: PaperSize::Letter,
        orientation: PageOrientation::Landscape,
        margin_top_mm: 25.0,
        margin_right_mm: 15.0,
        margin_bottom_mm: 25.0,
        margin_left_mm: 15.0,
        include_header_footer: false,
    };
    let out_pdf = dir.path().join("out/report.pdf");
    let mut request = base_request(&project_id, ExportFormat::Pdf, &out_pdf);
    request.doc_path = Some("Docs/Report.md".to_string());
    request.pdf = Some(layout.clone());
    let result = export_artifact_with_pdf_engine(&store, request, &mock)
        .await
        .expect("mock pdf export");
    assert_eq!(result.format, ExportFormat::Pdf);
    assert!(result.fallback_print_html_path.is_none());
    assert!(out_pdf.is_file());
    assert!(std::fs::read(&out_pdf)
        .expect("read mock pdf")
        .starts_with(b"%PDF-"));
    assert_eq!(
        captured_options.lock().expect("lock").as_ref(),
        Some(&layout)
    );

    let print_html = captured_html
        .lock()
        .expect("lock")
        .clone()
        .expect("captured print html");
    assert!(print_html.starts_with("<!DOCTYPE html>"));
    assert!(print_html.contains("@page {"));
    assert!(print_html.contains("size: Letter landscape;"));
    assert!(print_html.contains("margin: 25mm 15mm 25mm 15mm;"));
    assert!(print_html.contains("break-inside: avoid;"));
    assert!(print_html.contains("pre, blockquote, table, .math-block, figure {"));
    assert!(print_html.contains("break-after: avoid;"));
    assert!(print_html.contains("h1, h2, h3 {"));
    // Static media reference cards instead of blank players / iframes.
    assert!(print_html.contains("media-reference-card"));
    assert!(print_html.contains("[Video]"));
    assert!(print_html.contains("demo.mp4"));
    assert!(print_html.contains("[Audio]"));
    assert!(print_html.contains("voice.mp3"));
    assert!(print_html.contains("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
    assert!(!print_html.contains("<video controls"));
    assert!(!print_html.contains("<iframe"));
    assert!(!print_html.contains("<audio controls"));
    // Inline board + math still render.
    assert!(print_html.contains("class=\"papyrion-excalidraw-svg\""));
    assert!(print_html.contains("Flow Board"));
    assert!(print_html.contains("data-papyrion-math"));
    assert!(!print_html.contains("<script>alert"));
    assert!(print_html.contains("&lt;script&gt;alert"));
    assert!(!print_html.contains("javascript:alert"));
    assert_no_network_or_protocol_leaks(&print_html);
}

#[tokio::test]
async fn live_chromium_pdf_export_produces_valid_pdf() {
    let Some(executable) = detect_chromium_executable() else {
        eprintln!("Skipping live Chromium PDF test: no Chromium/Chrome/Edge binary detected");
        return;
    };
    eprintln!("Live Chromium PDF test using: {}", executable.display());

    let dir = TempDir::new().expect("tempdir");
    let store = LocalStorageBackend::create_project(&dir.path().join("project"), "Live PDF")
        .expect("create project");
    let project_id = store.config().id.clone();
    write_doc(
        &store,
        "Docs/Live.md",
        "---\ntitle: Live PDF Check\nstatus: final\n---\n\n# Live PDF Check\n\nThis document is rendered through headless Chromium.\n\n| Column | Value |\n| --- | --- |\n| Paper | Letter |\n| Engine | Chromium |\n\nInline math $x^2 + y^2 = z^2$.\n\n```rust\nfn live() -> bool {\n    true\n}\n```\n",
    );
    let out_pdf = dir.path().join("out/live.pdf");
    let mut request = base_request(&project_id, ExportFormat::Pdf, &out_pdf);
    request.doc_path = Some("Docs/Live.md".to_string());
    request.pdf = Some(PdfLayoutOptions {
        paper_size: PaperSize::A4,
        orientation: PageOrientation::Portrait,
        margin_top_mm: 20.0,
        margin_right_mm: 20.0,
        margin_bottom_mm: 20.0,
        margin_left_mm: 20.0,
        include_header_footer: false,
    });
    let result = export_artifact(&store, request)
        .await
        .expect("live chromium pdf export");
    assert_eq!(result.format, ExportFormat::Pdf);
    assert!(result.fallback_print_html_path.is_none());
    let bytes = std::fs::read(&out_pdf).expect("read live pdf");
    assert!(bytes.starts_with(b"%PDF-"), "PDF must start with %PDF-");
    assert!(
        bytes.len() > 1024,
        "PDF must be > 1 KB, got {} bytes",
        bytes.len()
    );
    eprintln!("Live Chromium PDF size: {} bytes", bytes.len());

    // Also confirm the engine struct reports the detected binary.
    let engine = ChromiumPdfEngine::auto();
    assert!(engine.executable().is_some());
}

// ---------------------------------------------------------------------------
// 4. Project ZIP export tests
// ---------------------------------------------------------------------------

fn seed_zip_project(root: &Path) -> (LocalStorageBackend, Vec<String>) {
    let store = LocalStorageBackend::create_project(root, "Zip Project").expect("create project");
    let png = tiny_png();
    write_doc(
        &store,
        "Notes/Architecture.md",
        "---\ntitle: Architecture\nstatus: draft\ntags:\n  - core\n---\n\n# Architecture\n\n![Diagram](../Assets/Images/a.png)\n\n[Design board](../Boards/Design.excalidraw)\n\n[Child Note](Sub/Child.md)\n",
    );
    write_doc(
        &store,
        "Notes/Sub/Child.md",
        "---\ntitle: Child\nstatus: draft\n---\n\n# Child\n\n[Back to Architecture](../Architecture.md)\n",
    );
    write_board(&store, "Boards/Design.excalidraw");
    write_asset(&store, "Assets/Images/a.png", &png);
    std::fs::write(root.join(".papyrion.tmp"), b"ignored temporary").expect("tmp file");

    // Disposable cache / recovery / versions / .git fixtures.
    std::fs::create_dir_all(root.join(".papyrion/cache")).expect("cache dir");
    std::fs::write(
        root.join(".papyrion/cache/index.sqlite"),
        b"SQLite cache bytes",
    )
    .expect("cache file");
    std::fs::create_dir_all(root.join(".papyrion/recovery")).expect("recovery dir");
    std::fs::write(
        root.join(".papyrion/recovery/test.journal.json"),
        b"{\"schemaVersion\":1}",
    )
    .expect("recovery file");
    std::fs::create_dir_all(root.join(".papyrion/versions/abc")).expect("versions dir");
    std::fs::write(
        root.join(".papyrion/versions/abc/index.json"),
        b"{\"snapshots\":[]}",
    )
    .expect("version file");
    std::fs::create_dir_all(root.join(".papyrion/sync")).expect("sync dir");
    std::fs::write(root.join(".papyrion/sync/state.json"), b"{}").expect("sync file");
    std::fs::create_dir_all(root.join(".papyrion/logs")).expect("logs dir");
    std::fs::write(root.join(".papyrion/logs/app.log"), b"log").expect("log file");
    std::fs::create_dir_all(root.join(".git")).expect(".git dir");
    std::fs::write(
        root.join(".git/config"),
        b"[core]\n\trepositoryformatversion = 0\n",
    )
    .expect("git config");
    std::fs::create_dir_all(root.join("Notes/Sub")).expect("nested dir");
    std::fs::write(
        root.join("Notes/partial.md.papyrion.partial"),
        b"partial temp",
    )
    .expect("partial file");

    let user_files = vec![
        "Notes/Architecture.md".to_string(),
        "Notes/Sub/Child.md".to_string(),
        "Boards/Design.excalidraw".to_string(),
        "Assets/Images/a.png".to_string(),
        ".papyrion/config.json".to_string(),
        ".gitignore".to_string(),
    ];
    (store, user_files)
}

#[tokio::test]
async fn project_zip_export_preserves_user_files_and_excludes_runtime_state() {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path().join("project");
    let (store, user_files) = seed_zip_project(&root);
    let project_id = store.config().id.clone();

    let zip_path = dir.path().join("exports/project.zip");
    let mut request = base_request(&project_id, ExportFormat::ProjectZip, &zip_path);
    request.project_zip = Some(ProjectZipOptions {
        include_git_folder: false,
        include_version_history: false,
    });
    let result = export_artifact(&store, request).await.expect("zip export");
    assert_eq!(result.format, ExportFormat::ProjectZip);
    assert!(zip_path.is_file());
    assert!(result.bytes_written > 0);

    let extracted_root = dir.path().join("extracted");
    std::fs::create_dir_all(&extracted_root).expect("extracted root");
    let names = extract_zip(&zip_path, &extracted_root);

    for user_file in &user_files {
        assert!(
            names.contains(user_file),
            "expected {user_file} in ZIP entries: {names:?}"
        );
        let original_hash = sha256_file(&root.join(user_file)).expect("hash original");
        let extracted_hash = sha256_file(&extracted_root.join(user_file)).expect("hash extracted");
        assert_eq!(
            original_hash, extracted_hash,
            "SHA-256 mismatch for {user_file}"
        );
    }
    for absent in [
        ".papyrion/cache/index.sqlite",
        ".papyrion/recovery/test.journal.json",
        ".papyrion/versions/abc/index.json",
        ".papyrion/sync/state.json",
        ".papyrion/logs/app.log",
        ".git/config",
        ".papyrion.tmp",
        "Notes/partial.md.papyrion.partial",
    ] {
        assert!(
            !names.contains(absent),
            "excluded path leaked into ZIP: {absent}"
        );
        assert!(
            !extracted_root.join(absent).exists(),
            "excluded path extracted: {absent}"
        );
    }
    assert!(
        !names.iter().any(|n| n.contains(".papyrion/cache/")),
        "cache leaked"
    );
    assert!(
        !names.iter().any(|n| n.contains(".papyrion/recovery/")),
        "recovery leaked"
    );

    // Every relative link inside extracted markdown resolves within the tree.
    for md_rel in ["Notes/Architecture.md", "Notes/Sub/Child.md"] {
        let raw = std::fs::read_to_string(extracted_root.join(md_rel)).expect("read md");
        let links = extract_links(&raw);
        assert!(!links.is_empty(), "expected links in {md_rel}");
        for link in links {
            if link.target.contains("://")
                || link.target.starts_with('#')
                || link.target.starts_with("mailto:")
                || link.target.starts_with("data:")
            {
                continue;
            }
            let resolved = resolve_link_in_tree(md_rel, &link.target)
                .unwrap_or_else(|| panic!("link escaped tree: {} in {md_rel}", link.target));
            assert!(
                extracted_root.join(&resolved).is_file(),
                "relative link {} in {md_rel} did not resolve to a file ({})",
                link.target,
                resolved.display()
            );
        }
    }

    // Inclusion flags for version history and .git.
    let full_zip = dir.path().join("exports/project-full.zip");
    let mut full_request = base_request(&project_id, ExportFormat::ProjectZip, &full_zip);
    full_request.project_zip = Some(ProjectZipOptions {
        include_git_folder: true,
        include_version_history: true,
    });
    export_artifact(&store, full_request)
        .await
        .expect("zip export with optional folders");
    let full_extracted = dir.path().join("extracted_full");
    std::fs::create_dir_all(&full_extracted).expect("full extracted root");
    let full_names = extract_zip(&full_zip, &full_extracted);
    assert!(full_names.contains(".papyrion/versions/abc/index.json"));
    assert!(full_names.contains(".git/config"));
    assert!(full_names.contains(".papyrion/config.json"));
    assert!(!full_names.contains(".papyrion/cache/index.sqlite"));
    assert!(!full_names.contains(".papyrion/recovery/test.journal.json"));
    assert!(!full_names.contains(".papyrion/sync/state.json"));
    assert!(!full_names.contains(".papyrion/logs/app.log"));
}

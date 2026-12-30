# ADR-005: Unified Export Pipeline & Trait-Based PDF Engine

- **Status:** Accepted
- **Date:** 2026-12-18
- **Requirements:** `REQ-16`, `AC-05`, `AC-06`, `AC-09`

## Context

Papyrion must export Markdown documents to Markdown (with assets), HTML (self-contained or asset-linked), and PDF (editorial typography, KaTeX LaTeX math, tables, code blocks, images, configurable margins and paper sizes), plus full Project ZIP archives, with automated test coverage and low implementation complexity.

## Decision

1. Build a single Rust HTML export generator in `crates/export` (`pulldown-cmark` + `syntect` syntax highlighting + offline-bundled KaTeX assets + `ammonia` sanitization + `excalidraw_svg` embeds) that powers BOTH **HTML Export** and **PDF Export**.
2. Abstract PDF generation behind a `PdfEngine` trait in `crates/export/src/pdf_export.rs`.
3. Provide `ChromiumPdfEngine` as the default implementation, invoking a system Chromium/Chrome/Edge binary in `--headless=new --print-to-pdf` mode with CSS `@page` rules for exact paper sizes (`A4`, `A5`, `Letter`, `Legal`), orientation, and mm margins.
4. If no Chromium binary is available at runtime, return a non-fatal fallback (`fallbackPrintHtmlPath`) so the desktop UI opens the native WebView print dialog with identical `@page` layout.

## Consequences

- **Positive:** Pixel-identical KaTeX math and editorial typography across HTML and PDF; avoids shipping a 250MB Chromium binary inside Tauri installers; avoids brittle `typst::World` boilerplate; easy for implementer agents to build and test deterministically.
- **Trade-off:** Silent headless PDF generation depends on an installed Chromium/Edge/Chrome binary (available on most developer/desktop systems and CI; clean WebView print fallback handles machines without it). Future pure-Rust backends can implement `PdfEngine` with zero API changes.

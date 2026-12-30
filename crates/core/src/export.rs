use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Markdown,
    Html,
    Pdf,
    ProjectZip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaperSize {
    #[serde(rename = "A4")]
    A4,
    #[serde(rename = "A5")]
    A5,
    #[serde(rename = "Letter")]
    Letter,
    #[serde(rename = "Legal")]
    Legal,
}

impl PaperSize {
    pub fn css_name(self) -> &'static str {
        match self {
            PaperSize::A4 => "A4",
            PaperSize::A5 => "A5",
            PaperSize::Letter => "Letter",
            PaperSize::Legal => "Legal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

impl PageOrientation {
    pub fn css_name(self) -> &'static str {
        match self {
            PageOrientation::Portrait => "portrait",
            PageOrientation::Landscape => "landscape",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfLayoutOptions {
    pub paper_size: PaperSize,
    pub orientation: PageOrientation,
    pub margin_top_mm: f32,
    pub margin_right_mm: f32,
    pub margin_bottom_mm: f32,
    pub margin_left_mm: f32,
    pub include_header_footer: bool,
}

impl Default for PdfLayoutOptions {
    fn default() -> Self {
        Self {
            paper_size: PaperSize::A4,
            orientation: PageOrientation::Portrait,
            margin_top_mm: 20.0,
            margin_right_mm: 20.0,
            margin_bottom_mm: 20.0,
            margin_left_mm: 20.0,
            include_header_footer: false,
        }
    }
}

impl PdfLayoutOptions {
    /// Formats the CSS `@page` `margin` property in millimetres.
    pub fn css_margin(&self) -> String {
        format!(
            "{}mm {}mm {}mm {}mm",
            format_mm(self.margin_top_mm),
            format_mm(self.margin_right_mm),
            format_mm(self.margin_bottom_mm),
            format_mm(self.margin_left_mm)
        )
    }

    /// Formats the CSS `@page` `size` property.
    pub fn css_size(&self) -> String {
        format!(
            "{} {}",
            self.paper_size.css_name(),
            self.orientation.css_name()
        )
    }
}

fn format_mm(value: f32) -> String {
    if (value.fract()).abs() < f32::EPSILON {
        format!("{}", value as i64)
    } else {
        let s = format!("{value:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlExportOptions {
    pub self_contained: bool,
    pub include_toc: bool,
}

impl Default for HtmlExportOptions {
    fn default() -> Self {
        Self {
            self_contained: true,
            include_toc: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkdownExportOptions {
    pub bundle_assets: bool,
    pub convert_wikilinks: bool,
}

impl Default for MarkdownExportOptions {
    fn default() -> Self {
        Self {
            bundle_assets: true,
            convert_wikilinks: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectZipOptions {
    pub include_git_folder: bool,
    pub include_version_history: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_path: Option<String>,
    pub format: ExportFormat,
    pub output_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PdfLayoutOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<HtmlExportOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markdown: Option<MarkdownExportOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_zip: Option<ProjectZipOptions>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub output_path: String,
    pub format: ExportFormat,
    pub bytes_written: u64,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_print_html_path: Option<String>,
}

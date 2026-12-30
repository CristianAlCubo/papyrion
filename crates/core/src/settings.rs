use serde::{Deserialize, Serialize};

/// Interface language. New/unknown languages fall back to English catalogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Es,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Es => "es",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReadingFontFamily {
    /// Editorial literary serif (new default).
    #[default]
    #[serde(rename = "newsreader")]
    Newsreader,
    /// Long-form book serif (Literata).
    #[serde(rename = "literata")]
    Literata,
    #[serde(rename = "source-serif-4")]
    SourceSerif4,
    /// Modern editorial sans (Instrument Sans).
    #[serde(rename = "instrument-sans")]
    InstrumentSans,
    #[serde(rename = "ibm-plex-sans")]
    IbmPlexSans,
    /// Crisp code/technical mono (JetBrains Mono).
    #[serde(rename = "jetbrains-mono")]
    JetBrainsMono,
    #[serde(rename = "ibm-plex-mono")]
    IbmPlexMono,
}

impl ReadingFontFamily {
    pub fn css_stack(self) -> &'static str {
        match self {
            ReadingFontFamily::Newsreader => {
                "'Newsreader', 'Source Serif 4', Georgia, 'Times New Roman', serif"
            }
            ReadingFontFamily::Literata => {
                "'Literata', 'Source Serif 4', Georgia, 'Times New Roman', serif"
            }
            ReadingFontFamily::SourceSerif4 => {
                "'Source Serif 4', 'Source Serif Pro', Georgia, 'Times New Roman', serif"
            }
            ReadingFontFamily::InstrumentSans => {
                "'Instrument Sans', 'IBM Plex Sans', system-ui, -apple-system, 'Segoe UI', sans-serif"
            }
            ReadingFontFamily::IbmPlexSans => {
                "'IBM Plex Sans', system-ui, -apple-system, 'Segoe UI', sans-serif"
            }
            ReadingFontFamily::JetBrainsMono => {
                "'JetBrains Mono', 'IBM Plex Mono', ui-monospace, 'SFMono-Regular', Menlo, monospace"
            }
            ReadingFontFamily::IbmPlexMono => {
                "'IBM Plex Mono', ui-monospace, 'SFMono-Regular', Menlo, monospace"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CodeBlockTheme {
    #[serde(rename = "editorial-dark")]
    EditorialDark,
    #[serde(rename = "editorial-light")]
    EditorialLight,
    #[default]
    #[serde(rename = "match-ui")]
    MatchUi,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingPreferences {
    #[serde(default)]
    pub font_family: ReadingFontFamily,
    #[serde(default = "default_font_size_px")]
    pub font_size_px: u32,
    #[serde(default = "default_content_width_px")]
    pub content_width_px: u32,
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    #[serde(default = "default_paragraph_spacing_em")]
    pub paragraph_spacing_em: f32,
    #[serde(default)]
    pub code_theme: CodeBlockTheme,
    #[serde(default = "default_code_font_size_px")]
    pub code_font_size_px: u32,
}

fn default_font_size_px() -> u32 {
    17
}
fn default_content_width_px() -> u32 {
    740
}
fn default_line_height() -> f32 {
    1.7
}
fn default_paragraph_spacing_em() -> f32 {
    1.15
}
fn default_code_font_size_px() -> u32 {
    14
}

impl Default for ReadingPreferences {
    fn default() -> Self {
        Self {
            font_family: ReadingFontFamily::Newsreader,
            font_size_px: 17,
            content_width_px: 740,
            line_height: 1.7,
            paragraph_spacing_em: 1.15,
            code_theme: CodeBlockTheme::MatchUi,
            code_font_size_px: 14,
        }
    }
}

fn default_autosave_debounce_ms() -> u64 {
    1000
}
fn default_sidebar_width_px() -> u32 {
    250
}
fn default_inspector_width_px() -> u32 {
    290
}
fn default_ui_zoom() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub theme: ThemeMode,
    /// Whole-interface zoom factor (0.5 = 50%, 1.0 = 100%, 2.0 = 200%).
    #[serde(default = "default_ui_zoom", alias = "noteZoom")]
    pub ui_zoom: f32,
    #[serde(default)]
    pub reading: ReadingPreferences,
    #[serde(default = "default_autosave_debounce_ms")]
    pub autosave_debounce_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_active_project_id: Option<String>,
    #[serde(default = "default_sidebar_width_px")]
    pub sidebar_width_px: u32,
    #[serde(default = "default_inspector_width_px")]
    pub inspector_width_px: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chromium_path: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: ThemeMode::Dark,
            ui_zoom: 1.0,
            reading: ReadingPreferences::default(),
            autosave_debounce_ms: 1000,
            last_active_project_id: None,
            sidebar_width_px: 250,
            inspector_width_px: 290,
            chromium_path: None,
        }
    }
}

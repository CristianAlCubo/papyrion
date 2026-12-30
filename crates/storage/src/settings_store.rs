use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use papyrion_core::{AppSettings, DomainError};

use crate::atomic::atomic_write_bytes;

/// Persistent app-level `settings.json` store for `AppSettings` and
/// `ReadingPreferences` (stored in the OS config dir, never inside projects).
pub struct SettingsStore {
    path: PathBuf,
    inner: Mutex<AppSettings>,
}

impl SettingsStore {
    pub fn open(path: &Path) -> Result<Self, DomainError> {
        let settings = if path.exists() {
            match fs::read_to_string(path) {
                Ok(raw) => serde_json::from_str::<AppSettings>(&raw).unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "corrupt settings.json; falling back to defaults");
                    AppSettings::default()
                }),
                Err(_) => AppSettings::default(),
            }
        } else {
            AppSettings::default()
        };
        Ok(Self {
            path: path.to_path_buf(),
            inner: Mutex::new(sanitize_settings(settings)),
        })
    }

    pub fn default_path() -> Result<PathBuf, DomainError> {
        let dirs =
            directories::ProjectDirs::from("com", "Papyrion", "Papyrion").ok_or_else(|| {
                DomainError::Internal("cannot determine OS config directory".to_string())
            })?;
        Ok(dirs.config_dir().join("settings.json"))
    }

    pub fn load(&self) -> Result<AppSettings, DomainError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| DomainError::Internal("settings mutex poisoned".to_string()))?;
        Ok(guard.clone())
    }

    pub fn save(&self, settings: AppSettings) -> Result<AppSettings, DomainError> {
        let sanitized = sanitize_settings(settings);
        let bytes = serde_json::to_vec_pretty(&sanitized)
            .map_err(|e| DomainError::Internal(format!("serialize settings: {e}")))?;
        atomic_write_bytes(&self.path, &bytes)?;
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| DomainError::Internal("settings mutex poisoned".to_string()))?;
        *guard = sanitized.clone();
        Ok(sanitized)
    }
}

fn sanitize_settings(mut settings: AppSettings) -> AppSettings {
    settings.autosave_debounce_ms = settings.autosave_debounce_ms.clamp(200, 10_000);
    settings.sidebar_width_px = settings.sidebar_width_px.clamp(160, 600);
    settings.inspector_width_px = settings.inspector_width_px.clamp(200, 600);
    settings.note_zoom = settings.note_zoom.clamp(0.5, 2.0);
    settings.reading.font_size_px = settings.reading.font_size_px.clamp(14, 24);
    settings.reading.content_width_px = settings.reading.content_width_px.clamp(560, 1100);
    settings.reading.line_height = settings.reading.line_height.clamp(1.3, 2.1);
    settings.reading.paragraph_spacing_em = settings.reading.paragraph_spacing_em.clamp(0.6, 2.0);
    settings.reading.code_font_size_px = settings.reading.code_font_size_px.clamp(12, 18);
    settings
}

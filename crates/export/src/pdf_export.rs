//! PDF export engine abstraction and headless Chromium implementation.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use papyrion_core::{DomainError, PdfLayoutOptions};
use papyrion_storage::atomic_write_bytes;
use tokio::process::Command;

/// Pluggable HTML -> PDF renderer. The default implementation invokes a
/// headless Chromium/Chrome binary; tests can provide a mock engine.
#[async_trait]
pub trait PdfEngine: Send + Sync {
    async fn render_html_to_pdf(
        &self,
        html_file_path: &Path,
        output_pdf_path: &Path,
        options: &PdfLayoutOptions,
    ) -> Result<(), DomainError>;
}

/// Resolves a Chromium-compatible executable in order:
/// explicit override -> `PAPYRION_CHROMIUM_PATH` env var -> auto-detection.
pub fn detect_chromium_executable() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("PAPYRION_CHROMIUM_PATH") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            let candidate = PathBuf::from(trimmed);
            if candidate.is_file() {
                return Some(candidate);
            }
            // Bare binary name on PATH.
            if let Some(found) = find_in_path(&candidate.to_string_lossy()) {
                return Some(found);
            }
        }
    }
    auto_detect_executable()
}

fn find_in_path(binary_name: &str) -> Option<PathBuf> {
    if binary_name.contains('/') || binary_name.contains('\\') {
        let p = PathBuf::from(binary_name);
        return p.is_file().then_some(p);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let with_exe = dir.join(format!("{binary_name}.exe"));
            if with_exe.is_file() {
                return Some(with_exe);
            }
        }
    }
    None
}

fn auto_detect_executable() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mac_paths = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        ];
        for candidate in mac_paths {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    #[cfg(windows)]
    {
        let mut windows_paths: Vec<PathBuf> = Vec::new();
        for env_key in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(env_key) {
                let base = PathBuf::from(base);
                windows_paths.push(base.join("Google/Chrome/Application/chrome.exe"));
                windows_paths.push(base.join("Microsoft/Edge/Application/msedge.exe"));
            }
        }
        for p in windows_paths {
            if p.is_file() {
                return Some(p);
            }
        }
    }

    let candidates: &[&str] = &[
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "msedge",
        "microsoft-edge",
        "microsoft-edge-stable",
        "brave-browser",
    ];
    for name in candidates {
        if let Some(found) = find_in_path(name) {
            return Some(found);
        }
    }
    None
}

/// Default headless Chromium PDF engine.
pub struct ChromiumPdfEngine {
    executable: Option<PathBuf>,
}

impl ChromiumPdfEngine {
    /// Builds an engine using the optional user-configured path first, then env
    /// var and auto-detection.
    pub fn new(executable_override: Option<PathBuf>) -> Self {
        let from_override = executable_override.filter(|p| p.is_file());
        let executable = from_override.or_else(detect_chromium_executable);
        Self { executable }
    }

    /// Auto-detects the Chromium executable.
    pub fn auto() -> Self {
        Self::new(None)
    }

    /// Returns the auto-detected Chromium-compatible executable path, if any.
    pub fn detect() -> Option<PathBuf> {
        detect_chromium_executable()
    }

    /// Forces a specific executable path (useful for tests).
    pub fn with_executable(path: PathBuf) -> Self {
        Self {
            executable: Some(path),
        }
    }

    pub fn executable(&self) -> Option<&Path> {
        self.executable.as_deref()
    }
}

impl Default for ChromiumPdfEngine {
    fn default() -> Self {
        Self::auto()
    }
}

fn path_to_file_url(path: &Path) -> String {
    let absolute = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let raw = absolute.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len() + 16);
    for byte in raw.as_bytes() {
        let ch = *byte as char;
        let unreserved = ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~' | '/');
        if unreserved || ch == ':' {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    if encoded.starts_with("//") {
        format!("file:{encoded}")
    } else if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

#[async_trait]
impl PdfEngine for ChromiumPdfEngine {
    async fn render_html_to_pdf(
        &self,
        html_file_path: &Path,
        output_pdf_path: &Path,
        options: &PdfLayoutOptions,
    ) -> Result<(), DomainError> {
        let executable = self.executable.as_ref().ok_or_else(|| {
            DomainError::Export(
                "Headless PDF browser not found: no Chromium/Chrome/Edge executable available"
                    .to_string(),
            )
        })?;
        if !executable.is_file() {
            return Err(DomainError::Export(format!(
                "PDF browser executable does not exist: {}",
                executable.display()
            )));
        }
        if !html_file_path.is_file() {
            return Err(DomainError::Export(format!(
                "print HTML file not found: {}",
                html_file_path.display()
            )));
        }

        let temp_dir = tempfile::Builder::new()
            .prefix("papyrion-pdf-")
            .tempdir_in(std::env::temp_dir())
            .map_err(|e| DomainError::io("create PDF temp dir", e))?;
        let tmp_pdf_path = temp_dir.path().join("output.pdf");
        let profile_dir = temp_dir.path().join("chromium-profile");

        let mut cmd = Command::new(executable);
        cmd.arg("--headless=new")
            .arg("--disable-gpu")
            .arg("--no-sandbox")
            .arg("--disable-dev-shm-usage")
            .arg("--run-all-compositor-stages-before-draw")
            .arg("--virtual-time-budget=5000")
            .arg("--disable-extensions")
            .arg("--disable-background-networking");
        let mut profile_arg = OsString::from("--user-data-dir=");
        profile_arg.push(&profile_dir);
        cmd.arg(profile_arg);
        let mut pdf_arg = OsString::from("--print-to-pdf=");
        pdf_arg.push(&tmp_pdf_path);
        cmd.arg(pdf_arg);
        if !options.include_header_footer {
            cmd.arg("--no-pdf-header-footer");
        }
        cmd.arg(path_to_file_url(html_file_path));
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let output = tokio::time::timeout(Duration::from_secs(90), cmd.output())
            .await
            .map_err(|_| DomainError::Export("headless PDF renderer timed out".to_string()))?
            .map_err(|e| {
                DomainError::io(format!("launch PDF browser {}", executable.display()), e)
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let tail: String = stderr
                .chars()
                .rev()
                .take(600)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            return Err(DomainError::Export(format!(
                "headless PDF renderer exited with {}: {}",
                output.status,
                tail.trim()
            )));
        }

        let pdf_bytes = std::fs::read(&tmp_pdf_path).map_err(|e| {
            DomainError::Export(format!(
                "headless PDF renderer did not produce output {}: {e}",
                tmp_pdf_path.display()
            ))
        })?;
        if pdf_bytes.len() < 5 || !pdf_bytes.starts_with(b"%PDF-") {
            return Err(DomainError::Export(
                "headless PDF renderer produced an invalid PDF header".to_string(),
            ));
        }

        atomic_write_bytes(output_pdf_path, &pdf_bytes)?;
        Ok(())
    }
}

/// Helper for tests that need a deterministic path to a print HTML file.
pub fn print_html_sibling_path(output_pdf_path: &Path) -> PathBuf {
    let mut os = output_pdf_path.as_os_str().to_os_string();
    os.push(".print.html");
    PathBuf::from(os)
}

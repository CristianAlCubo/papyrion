use crate::error::DomainError;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// A validated, normalized project-relative POSIX path.
///
/// Canonical form: `/` separators, no leading slash, no trailing slash,
/// no empty segments, no `.` / `..` segments, no control characters,
/// no Windows drive prefixes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RelPath(String);

impl RelPath {
    /// Parses and validates a raw path string into a canonical `RelPath`.
    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        if raw.trim().is_empty() {
            return Err(DomainError::Validation(
                "path must not be empty".to_string(),
            ));
        }
        if raw.chars().any(|c| c == '\0' || c.is_control()) {
            return Err(DomainError::Validation(
                "path must not contain null or control characters".to_string(),
            ));
        }

        // Normalize Windows separators before validation so `a\..\b` is caught.
        let normalized_sep = raw.replace('\\', "/");

        if normalized_sep.starts_with('/') {
            return Err(DomainError::PathOutsideProject(format!(
                "absolute path not allowed: {raw}"
            )));
        }

        // Reject Windows drive prefixes such as `C:/foo` or `c:\foo`.
        let bytes = normalized_sep.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(DomainError::PathOutsideProject(format!(
                "drive-prefixed path not allowed: {raw}"
            )));
        }

        let mut segments: Vec<&str> = Vec::new();
        for segment in normalized_sep.split('/') {
            if segment.is_empty() {
                // Collapse duplicate/trailing slashes.
                continue;
            }
            if segment == "." || segment == ".." {
                return Err(DomainError::PathOutsideProject(format!(
                    "path traversal segment not allowed: {raw}"
                )));
            }
            if segment.contains('\0') {
                return Err(DomainError::Validation(
                    "path must not contain null bytes".to_string(),
                ));
            }
            segments.push(segment);
        }

        if segments.is_empty() {
            return Err(DomainError::Validation("path has no segments".to_string()));
        }

        Ok(Self(segments.join("/")))
    }

    /// Creates a `RelPath` from already-trusted components (still validated).
    pub fn from_parts(parts: &[&str]) -> Result<Self, DomainError> {
        if parts.is_empty() {
            return Err(DomainError::Validation("path has no segments".to_string()));
        }
        Self::parse(&parts.join("/"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }

    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// True when the path is inside the internal `.papyrion/` directory.
    pub fn is_internal_papyrion(&self) -> bool {
        self.0 == ".papyrion" || self.0.starts_with(".papyrion/")
    }

    /// Returns true if this is the portable project config file.
    pub fn is_project_config(&self) -> bool {
        self.0 == ".papyrion/config.json"
    }

    /// Parent directory, or `None` when the path is at the project root.
    pub fn parent(&self) -> Option<RelPath> {
        let (parent, _) = self.0.rsplit_once('/')?;
        if parent.is_empty() {
            None
        } else {
            Some(RelPath(parent.to_string()))
        }
    }

    /// Final path segment (file or folder name).
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(self.0.as_str())
    }

    /// Filename without its final extension.
    pub fn stem(&self) -> &str {
        let name = self.file_name();
        match name.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem,
            _ => name,
        }
    }

    /// Extension without the leading dot.
    pub fn extension(&self) -> Option<&str> {
        let name = self.file_name();
        let (_, ext) = name.rsplit_once('.')?;
        if ext.is_empty() {
            None
        } else {
            Some(ext)
        }
    }

    /// Joins another validated relative path onto this path.
    pub fn join(&self, other: &RelPath) -> RelPath {
        RelPath(format!("{}/{}", self.0, other.0))
    }

    /// Returns a sibling path with the same parent and a new file name.
    pub fn with_file_name(&self, name: &str) -> Result<RelPath, DomainError> {
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            return Err(DomainError::Validation(format!(
                "invalid file name: {name}"
            )));
        }
        match self.parent() {
            Some(parent) => RelPath::parse(&format!("{}/{}", parent.as_str(), name)),
            None => RelPath::parse(name),
        }
    }

    pub fn is_markdown(&self) -> bool {
        self.extension()
            .map(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
            .unwrap_or(false)
    }

    pub fn is_excalidraw(&self) -> bool {
        self.extension()
            .map(|ext| ext.eq_ignore_ascii_case("excalidraw"))
            .unwrap_or(false)
    }
}

impl fmt::Display for RelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for RelPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for RelPath {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        RelPath::parse(&value)
    }
}

impl From<RelPath> for String {
    fn from(value: RelPath) -> Self {
        value.0
    }
}

impl FromStr for RelPath {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        RelPath::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_and_normalizes_valid_paths() {
        assert_eq!(
            RelPath::parse("Notes/Arch.md").unwrap().as_str(),
            "Notes/Arch.md"
        );
        assert_eq!(RelPath::parse("README.md").unwrap().as_str(), "README.md");
        assert_eq!(
            RelPath::parse("Assets/Images/a b.png").unwrap().as_str(),
            "Assets/Images/a b.png"
        );
        assert_eq!(
            RelPath::parse("Notes\\Arch.md").unwrap().as_str(),
            "Notes/Arch.md"
        );
        assert_eq!(
            RelPath::parse("Notes//Sub///Arch.md").unwrap().as_str(),
            "Notes/Sub/Arch.md"
        );
        assert_eq!(RelPath::parse("Notes/Sub/").unwrap().as_str(), "Notes/Sub");
    }

    #[test]
    fn rejects_unsafe_paths() {
        let bad = [
            "/etc/passwd",
            "../secret.md",
            "Notes/../../secret.md",
            "Notes/..\\..\\secret.md",
            "C:/Windows/win.ini",
            "c:\\Windows\\win.ini",
            "foo\0bar.md",
            "./a.md",
            "Notes/./a.md",
            "",
            "   ",
            "..",
            ".",
            "\\absolute",
        ];
        for raw in bad {
            assert!(
                RelPath::parse(raw).is_err(),
                "expected rejection for {raw:?}"
            );
        }
    }

    #[test]
    fn detects_papyrion_internal_paths() {
        let p = RelPath::parse(".papyrion/cache/index.sqlite").unwrap();
        assert!(p.is_internal_papyrion());
        assert!(!p.is_project_config());
        let cfg = RelPath::parse(".papyrion/config.json").unwrap();
        assert!(cfg.is_internal_papyrion());
        assert!(cfg.is_project_config());
        assert!(!RelPath::parse("Notes/.papyrion.md")
            .unwrap()
            .is_internal_papyrion());
    }

    #[test]
    fn path_components_work() {
        let p = RelPath::parse("Notes/Sub/Arch.md").unwrap();
        assert_eq!(p.parent().unwrap().as_str(), "Notes/Sub");
        assert_eq!(p.file_name(), "Arch.md");
        assert_eq!(p.stem(), "Arch");
        assert_eq!(p.extension(), Some("md"));
        assert!(p.is_markdown());
        assert_eq!(
            p.with_file_name("New.md").unwrap().as_str(),
            "Notes/Sub/New.md"
        );
        assert_eq!(RelPath::parse("README.md").unwrap().parent(), None);
        assert!(RelPath::parse("Boards/A.excalidraw")
            .unwrap()
            .is_excalidraw());
    }
}

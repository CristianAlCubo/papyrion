use std::fs;
use std::path::Path;

use papyrion_core::{DomainError, FileKind, RelPath};
use serde::{Deserialize, Serialize};

use crate::atomic::atomic_write_bytes;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetImportResult {
    pub asset_rel_path: String,
    pub markdown_rel_path: String,
    pub kind: FileKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetCategory {
    Images,
    Videos,
    Audio,
    Attachments,
}

fn classify_extension(ext: Option<&str>) -> (AssetCategory, FileKind) {
    match ext.map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png") | Some("jpg") | Some("jpeg") | Some("gif") | Some("webp") | Some("svg")
        | Some("bmp") | Some("avif") => (AssetCategory::Images, FileKind::Image),
        Some("mp4") | Some("webm") | Some("mov") | Some("mkv") | Some("avi") => {
            (AssetCategory::Videos, FileKind::Video)
        }
        Some("mp3") | Some("wav") | Some("ogg") | Some("flac") | Some("m4a") | Some("aac") => {
            (AssetCategory::Audio, FileKind::Audio)
        }
        _ => (AssetCategory::Attachments, FileKind::Other),
    }
}

fn category_dir(category: AssetCategory) -> &'static str {
    match category {
        AssetCategory::Images => "Images",
        AssetCategory::Videos => "Videos",
        AssetCategory::Audio => "Audio",
        AssetCategory::Attachments => "Attachments",
    }
}

/// Computes a relative Markdown link from `source_doc` to `target`.
pub fn compute_relative_markdown_link(source_doc: &RelPath, target: &RelPath) -> String {
    let source_dir = source_doc.parent();
    let from_parts: Vec<&str> = source_dir
        .as_ref()
        .map(|p| p.segments().collect())
        .unwrap_or_default();
    let to_parts: Vec<&str> = target.segments().collect();

    let mut common = 0usize;
    while common < from_parts.len()
        && common + 1 < to_parts.len()
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }

    let up = from_parts.len() - common;
    let mut out = if up == 0 {
        "./".to_string()
    } else {
        "../".repeat(up)
    };
    let rest: Vec<String> = to_parts[common..]
        .iter()
        .map(|seg| seg.replace('(', "%28").replace(')', "%29"))
        .collect();
    out.push_str(&rest.join("/"));
    out
}

fn sanitize_file_name(file_name: &str) -> String {
    let base = file_name
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("asset")
        .to_string();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '\0')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "asset".to_string()
    } else {
        trimmed.to_string()
    }
}

fn split_name_ext(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    }
}

fn unique_asset_name(dir: &Path, file_name: &str) -> String {
    if !dir.join(file_name).exists() {
        return file_name.to_string();
    }
    let (stem, ext) = split_name_ext(file_name);
    let mut counter = 2u32;
    loop {
        let candidate = match ext {
            Some(ext) => format!("{stem}-{counter}.{ext}"),
            None => format!("{stem}-{counter}"),
        };
        if !dir.join(&candidate).exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Imports raw bytes into `Assets/{Images,Videos,Audio,Attachments}/`.
pub fn import_asset_bytes(
    project_root: &Path,
    source_doc_path: &RelPath,
    file_name: &str,
    bytes: &[u8],
) -> Result<AssetImportResult, DomainError> {
    if source_doc_path.is_internal_papyrion() {
        return Err(DomainError::Validation(
            "cannot import assets into an internal .papyrion path".to_string(),
        ));
    }
    let clean_name = sanitize_file_name(file_name);
    let ext = split_name_ext(&clean_name).1;
    let (category, kind) = classify_extension(ext);
    let dir_rel = format!("Assets/{}", category_dir(category));
    let dir_path = project_root.join(&dir_rel);
    fs::create_dir_all(&dir_path)
        .map_err(|e| DomainError::io(format!("create dir {}", dir_path.display()), e))?;

    let unique_name = unique_asset_name(&dir_path, &clean_name);
    let asset_rel = RelPath::parse(&format!("{dir_rel}/{unique_name}"))?;
    let asset_path = project_root.join(asset_rel.as_str());
    atomic_write_bytes(&asset_path, bytes)?;

    let markdown_rel_path = compute_relative_markdown_link(source_doc_path, &asset_rel);
    Ok(AssetImportResult {
        asset_rel_path: asset_rel.as_str().to_string(),
        markdown_rel_path,
        kind,
    })
}

/// Imports an existing file from disk into the project `Assets/` folder.
pub fn import_asset_from_file(
    project_root: &Path,
    source_doc_path: &RelPath,
    source_file_path: &Path,
) -> Result<AssetImportResult, DomainError> {
    let file_name = source_file_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| DomainError::Validation("source file has no valid file name".to_string()))?;
    let bytes = fs::read(source_file_path).map_err(|e| {
        DomainError::io(
            format!("read source asset {}", source_file_path.display()),
            e,
        )
    })?;
    import_asset_bytes(project_root, source_doc_path, file_name, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn relative_links_match_js_helper() {
        let src = RelPath::parse("Notes/Sub/A.md").unwrap();
        let asset = RelPath::parse("Assets/Images/pic.png").unwrap();
        assert_eq!(
            compute_relative_markdown_link(&src, &asset),
            "../../Assets/Images/pic.png"
        );
        let src2 = RelPath::parse("Notes/A.md").unwrap();
        let asset2 = RelPath::parse("Assets/Videos/demo.mp4").unwrap();
        assert_eq!(
            compute_relative_markdown_link(&src2, &asset2),
            "../Assets/Videos/demo.mp4"
        );
    }

    #[test]
    fn routes_by_extension_and_avoids_collisions() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let note = RelPath::parse("Notes/Sub/Report.md").unwrap();

        let png = import_asset_bytes(root, &note, "diagram.png", b"png-bytes").unwrap();
        assert_eq!(png.asset_rel_path, "Assets/Images/diagram.png");
        assert_eq!(png.kind, FileKind::Image);
        assert_eq!(png.markdown_rel_path, "../../Assets/Images/diagram.png");

        // Collision appends -2, -3 without overwriting.
        let png2 = import_asset_bytes(root, &note, "diagram.png", b"png-bytes-2").unwrap();
        assert_eq!(png2.asset_rel_path, "Assets/Images/diagram-2.png");
        let png3 = import_asset_bytes(root, &note, "diagram.png", b"png-bytes-3").unwrap();
        assert_eq!(png3.asset_rel_path, "Assets/Images/diagram-3.png");
        assert_eq!(
            fs::read(root.join("Assets/Images/diagram.png")).unwrap(),
            b"png-bytes"
        );

        let mp4 = import_asset_bytes(root, &note, "clip.mp4", b"video").unwrap();
        assert_eq!(mp4.asset_rel_path, "Assets/Videos/clip.mp4");
        assert_eq!(mp4.kind, FileKind::Video);
        let mp3 = import_asset_bytes(root, &note, "voice.mp3", b"audio").unwrap();
        assert_eq!(mp3.asset_rel_path, "Assets/Audio/voice.mp3");
        assert_eq!(mp3.kind, FileKind::Audio);
        let pdf = import_asset_bytes(root, &note, "paper.pdf", b"%PDF-1.4").unwrap();
        assert_eq!(pdf.asset_rel_path, "Assets/Attachments/paper.pdf");
        assert_eq!(pdf.kind, FileKind::Other);

        // Unsafe/empty names are sanitized into the assets folder.
        let weird = import_asset_bytes(root, &note, "../evil.png", b"x").unwrap();
        assert_eq!(weird.asset_rel_path, "Assets/Images/evil.png");
        let empty = import_asset_bytes(root, &note, "   ", b"x").unwrap();
        assert_eq!(empty.asset_rel_path, "Assets/Attachments/asset");
    }

    #[test]
    fn imports_from_existing_source_file() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        let source = tmp.path().join("photo.jpg");
        fs::write(&source, b"jpeg-data").unwrap();
        let note = RelPath::parse("Notes/A.md").unwrap();
        let result = import_asset_from_file(&root, &note, &source).unwrap();
        assert_eq!(result.asset_rel_path, "Assets/Images/photo.jpg");
        assert_eq!(result.markdown_rel_path, "../Assets/Images/photo.jpg");
        assert_eq!(
            fs::read(root.join("Assets/Images/photo.jpg")).unwrap(),
            b"jpeg-data"
        );
    }
}

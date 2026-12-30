use std::fs;
use std::path::Path;

use papyrion_core::{DomainError, RelPath};
use papyrion_storage::LocalStorageBackend;
use tempfile::TempDir;

#[test]
fn path_traversal_battery_is_rejected() {
    let tmp = TempDir::new().unwrap();
    let parent = tmp.path();
    let project_root = parent.join("project");
    let backend = LocalStorageBackend::create_project(&project_root, "Security").unwrap();

    let null_payload = format!("a/b/{}c.md", '\0');
    let traversal_paths: Vec<String> = vec![
        "../outside.md".into(),
        "Notes/../../outside.md".into(),
        "/etc/passwd".into(),
        "C:\\Windows\\System32".into(),
        "Notes\\..\\outside.md".into(),
        null_payload,
        "".into(),
    ];

    for raw in &traversal_paths {
        // Raw string parsing fails for traversal/control paths.
        assert!(RelPath::parse(raw).is_err(), "RelPath must reject {raw:?}");
        assert!(
            backend.validate_public_path(raw).is_err(),
            "public validation must reject {raw:?}"
        );
        assert!(
            backend.create_folder(raw).is_err(),
            "create_folder must reject {raw:?}"
        );
        assert!(
            backend.delete_entry(raw).is_err(),
            "delete_entry must reject {raw:?}"
        );
        assert!(
            backend
                .rename_or_move(raw, "Notes/moved.md", false)
                .is_err(),
            "rename source must reject {raw:?}"
        );
        assert!(
            backend
                .rename_or_move("Notes/placeholder.md", raw, false)
                .is_err(),
            "rename target must reject {raw:?}"
        );
    }

    // Internal .papyrion paths parse as RelPath but public APIs must reject them.
    let internal_paths = [
        ".papyrion/cache/index.sqlite",
        ".papyrion/config.json",
        ".papyrion/recovery/x.journal.json",
        ".papyrion",
    ];
    for raw in internal_paths {
        assert!(
            backend.validate_public_path(raw).is_err(),
            "public validation must reject {raw:?}"
        );
        assert!(
            backend.create_folder(raw).is_err(),
            "create_folder must reject {raw:?}"
        );
        assert!(
            backend.delete_entry(raw).is_err(),
            "delete_entry must reject {raw:?}"
        );
        assert!(
            backend
                .rename_or_move("Notes/placeholder.md", raw, false)
                .is_err(),
            "rename target must reject {raw:?}"
        );
        let parsed = RelPath::parse(raw).unwrap();
        assert!(
            backend.write_document(&parsed, "pwn", None).is_err(),
            "write_document must reject {raw:?}"
        );
        assert!(
            backend.write_binary(&parsed, b"pwn", None).is_err(),
            "write_binary must reject {raw:?}"
        );
    }

    // No outside file was ever created.
    assert!(!parent.join("outside.md").exists());
    assert!(!project_root.join("Notes/../../outside.md").exists());

    // Existing internal config/cache must remain untouched.
    assert!(project_root.join(".papyrion/config.json").is_file());
    assert!(project_root.join(".papyrion/cache/index.sqlite").is_file());
}

#[cfg(unix)]
#[test]
fn symlink_escapes_fail_with_path_outside_project() {
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new().unwrap();
    let project_root = tmp.path().join("project");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.md"), "secret").unwrap();
    fs::write(outside.join("image.png"), b"secret-image").unwrap();

    let backend = LocalStorageBackend::create_project(&project_root, "Security").unwrap();

    // Symlinked file
    symlink(
        outside.join("secret.md"),
        project_root.join("Notes/link.md"),
    )
    .unwrap();
    let link_rel = RelPath::parse("Notes/link.md").unwrap();
    assert!(matches!(
        backend.read_document(&link_rel),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.write_document(&link_rel, "pwn", None),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.delete_entry("Notes/link.md"),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.rename_or_move("Notes/link.md", "Notes/other.md", false),
        Err(DomainError::PathOutsideProject(_))
    ));

    // Symlinked directory used as asset reference / document folder.
    symlink(&outside, project_root.join("LinkedDir")).unwrap();
    let via_dir = RelPath::parse("LinkedDir/doc.md").unwrap();
    assert!(matches!(
        backend.write_document(&via_dir, "pwn", None),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.import_asset_bytes(&via_dir, "a.png", b"bytes"),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.read_binary(&RelPath::parse("LinkedDir/image.png").unwrap()),
        Err(DomainError::PathOutsideProject(_))
    ));

    // Symlinked asset inside Assets pointing outside.
    symlink(
        outside.join("image.png"),
        project_root.join("Assets/Images/exported.png"),
    )
    .unwrap();
    assert!(matches!(
        backend.read_binary(&RelPath::parse("Assets/Images/exported.png").unwrap()),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.resolve_asset_file("Assets/Images/exported.png"),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.delete_entry("Assets/Images/exported.png"),
        Err(DomainError::PathOutsideProject(_))
    ));

    // Outside content is untouched.
    assert_eq!(
        fs::read_to_string(outside.join("secret.md")).unwrap(),
        "secret"
    );
    assert_eq!(
        fs::read(outside.join("image.png")).unwrap(),
        b"secret-image"
    );
}

#[test]
fn markdown_html_renderer_strips_xss_vectors() {
    let payload = "# Safe heading\n\n<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[bad](javascript:alert(1))\n\n[bad2](vbscript:msgbox(1))\n\nNormal **bold** text.\n";
    let html = papyrion_markdown::render_markdown_html(payload).unwrap();
    let lower = html.to_lowercase();
    assert!(!lower.contains("<script"), "script tag leaked: {html}");
    // Raw HTML is escaped rather than emitted as live tags/attributes.
    assert!(!lower.contains("<img"), "raw img tag leaked: {html}");
    assert!(
        !lower.contains("href=\"javascript:") && !lower.contains("href='javascript:"),
        "javascript URI leaked into href: {html}"
    );
    assert!(
        !lower.contains("href=\"vbscript:") && !lower.contains("href='vbscript:"),
        "vbscript URI leaked into href: {html}"
    );
    assert!(html.contains("<strong>bold</strong>"));
    assert!(html.contains("Safe heading"));
}

#[test]
fn frontend_has_no_hardcoded_hex_colors_outside_tokens_css() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("repo root");

    let roots = [
        repo_root.join("packages/ui/src"),
        repo_root.join("apps/desktop/src"),
    ];

    let mut offenders: Vec<String> = Vec::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&root).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "tokens.css" {
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext, "ts" | "tsx" | "css" | "js" | "jsx") {
                continue;
            }
            let content = match fs::read_to_string(path) {
                Ok(c) => c,
                Err(_) => continue,
            };
            for (idx, line) in content.lines().enumerate() {
                let lower = line.to_lowercase();
                // Excalidraw native default canvas JSON color is intentionally
                // allowed (see docs/phases/PHASE_12.md audit note).
                if lower.contains("viewbackgroundcolor")
                    || lower.contains("default_board")
                    || lower.contains("excalidraw")
                {
                    continue;
                }
                if contains_hex_color(line) {
                    offenders.push(format!(
                        "{}:{}: {}",
                        path.strip_prefix(repo_root).unwrap_or(path).display(),
                        idx + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "Hardcoded hex colors found outside tokens.css:\n{}",
        offenders.join("\n")
    );
}

fn contains_hex_color(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i + 6 < bytes.len() {
        if bytes[i] == b'#' {
            let is_hex = bytes[i + 1..i + 7].iter().all(|b| b.is_ascii_hexdigit());
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after_ok = i + 7 >= bytes.len() || !bytes[i + 7].is_ascii_alphanumeric();
            if is_hex && before_ok && after_ok {
                // Ignore 3/4-digit and selectors like #abc123 only if 6 hex chars.
                return true;
            }
        }
        i += 1;
    }
    false
}

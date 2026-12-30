use std::fs;
use std::path::Path;
use std::process::Command;

use papyrion_core::{RelPath, SearchQuery};
use papyrion_storage::LocalStorageBackend;
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to launch git");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

fn git_ok(dir: &Path, args: &[&str]) -> String {
    let (ok, stdout, stderr) = git(dir, args);
    assert!(ok, "git {:?} failed: {stderr}", args);
    stdout
}

#[test]
fn project_is_a_clean_git_repository_and_clones_rebuild_cleanly() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let clone = tmp.path().join("clone");

    let backend = LocalStorageBackend::create_project(&repo, "Git Project").unwrap();
    let note_a = RelPath::parse("Notes/Architecture.md").unwrap();
    let note_b = RelPath::parse("Notes/Sub/Details.md").unwrap();
    backend
        .write_document(
            &note_a,
            "---\ntitle: Architecture\ntags:\n  - rust\n---\n\nSee [[Details]] and ![pic](../Assets/Images/pic.png).\n",
            None,
        )
        .unwrap();
    backend
        .write_document(
            &note_b,
            "---\ntitle: Details\n---\n\nBack to [[Architecture]].\n",
            None,
        )
        .unwrap();
    backend
        .import_asset_bytes(&note_a, "pic.png", b"fake-png-bytes")
        .unwrap();
    backend.create_board("Boards/Design.excalidraw").unwrap();
    backend.create_checkpoint(&note_a, Some("Initial")).unwrap();
    backend
        .write_recovery_journal(&note_a, "unsaved draft", None)
        .unwrap();

    // External sync state (gitignored).
    let sync_dir = repo.join(".papyrion/sync");
    fs::create_dir_all(&sync_dir).unwrap();
    fs::write(
        sync_dir.join("state.json"),
        r#"{"schemaVersion":1,"serverUrl":"https://example.invalid","remoteProjectId":"p","deviceId":"d","lastSyncedRev":1,"baseFiles":{},"unresolvedConflicts":[]}"#,
    )
    .unwrap();
    // Internal disposable cache exists.
    assert!(repo.join(".papyrion/cache/index.sqlite").is_file());
    // Temp artifacts should be ignored too.
    fs::write(repo.join("Notes/scratch.papyrion.tmp"), "tmp").unwrap();

    git_ok(&repo, &["init"]);
    git_ok(&repo, &["config", "user.email", "test@papyrion.invalid"]);
    git_ok(&repo, &["config", "user.name", "Papyrion Test"]);

    let status = git_ok(&repo, &["status", "--porcelain", "-uall"]);
    let lines: Vec<&str> = status.lines().collect();
    let paths: Vec<&str> = lines
        .iter()
        .filter_map(|l| l.get(3..))
        .map(|p| p.trim_matches('"'))
        .collect();

    // Tracked candidates MUST appear as untracked (not ignored).
    for expected in [
        ".gitignore",
        ".papyrion/config.json",
        "Notes/Architecture.md",
        "Notes/Sub/Details.md",
        "Boards/Design.excalidraw",
        "Assets/Images/pic.png",
    ] {
        assert!(
            paths.contains(&expected),
            "expected {expected} to be visible to git; status:\n{status}"
        );
    }

    // Internal artifacts MUST NOT appear in git status (ignored).
    for p in &paths {
        for forbidden_prefix in [
            ".papyrion/cache/",
            ".papyrion/recovery/",
            ".papyrion/versions/",
            ".papyrion/sync/",
            ".papyrion/logs/",
        ] {
            assert!(
                !p.starts_with(forbidden_prefix),
                "{p} should be gitignored, status:\n{status}"
            );
        }
        assert!(
            !p.ends_with(".papyrion.tmp") && !p.ends_with(".papyrion.partial"),
            "{p} should be gitignored"
        );
    }

    // Explicit check-ignore assertions.
    for ignored in [
        ".papyrion/cache/index.sqlite",
        ".papyrion/sync/state.json",
        "Notes/scratch.papyrion.tmp",
    ] {
        let (ok, _out, _err) = git(&repo, &["check-ignore", "-q", ignored]);
        assert!(ok, "{ignored} must be ignored by .gitignore");
    }
    for tracked in [
        ".papyrion/config.json",
        "Notes/Architecture.md",
        "Boards/Design.excalidraw",
        "Assets/Images/pic.png",
    ] {
        let (ok, _out, _err) = git(&repo, &["check-ignore", "-q", tracked]);
        assert!(!ok, "{tracked} must NOT be ignored");
    }

    // Commit and verify tracked file list.
    git_ok(&repo, &["add", "-A"]);
    // scratch tmp file is ignored so it isn't staged; remove it before commit to keep repo clean.
    fs::remove_file(repo.join("Notes/scratch.papyrion.tmp")).unwrap();
    git_ok(&repo, &["commit", "-m", "initial"]);
    let tracked = git_ok(&repo, &["ls-files"]);
    let tracked_paths: Vec<&str> = tracked.lines().collect();
    assert!(tracked_paths.contains(&".papyrion/config.json"));
    assert!(tracked_paths.contains(&"Notes/Architecture.md"));
    assert!(tracked_paths.contains(&"Boards/Design.excalidraw"));
    assert!(tracked_paths.contains(&"Assets/Images/pic.png"));
    assert!(!tracked_paths
        .iter()
        .any(|p| p.starts_with(".papyrion/cache/")));
    assert!(!tracked_paths
        .iter()
        .any(|p| p.starts_with(".papyrion/recovery/")));
    assert!(!tracked_paths
        .iter()
        .any(|p| p.starts_with(".papyrion/versions/")));
    assert!(!tracked_paths
        .iter()
        .any(|p| p.starts_with(".papyrion/sync/")));

    drop(backend);

    // Clone into a brand-new directory and open with Papyrion.
    let clone_arg = clone.to_str().unwrap();
    git_ok(tmp.path(), &["clone", repo.to_str().unwrap(), clone_arg]);
    assert!(!clone.join(".papyrion/cache/index.sqlite").exists());
    assert!(clone.join(".git").is_dir());

    let opened = LocalStorageBackend::open_project(&clone).unwrap();
    assert!(clone.join(".papyrion/cache/index.sqlite").is_file());

    // All user content is present and indexed automatically.
    let doc = opened.read_document(&note_a).unwrap();
    assert!(doc.raw_content.contains("See [[Details]]"));
    let backlinks = opened.get_document_links(&note_b).unwrap().backlinks;
    assert!(backlinks
        .iter()
        .any(|b| b.source_path == "Notes/Architecture.md"));
    let board = opened
        .read_board(&RelPath::parse("Boards/Design.excalidraw").unwrap())
        .unwrap();
    assert!(board.json_content.contains("\"excalidraw\""));
    let asset = opened
        .read_binary(&RelPath::parse("Assets/Images/pic.png").unwrap())
        .unwrap();
    assert_eq!(asset, b"fake-png-bytes");

    let hits = opened
        .search(&SearchQuery {
            text: "Details".to_string(),
            filter: None,
            limit: None,
        })
        .unwrap();
    assert!(!hits.is_empty());
    let tree = opened.list_tree().unwrap();
    assert!(tree.iter().any(|n| n.name == "Notes"));
    assert!(!tree.iter().any(|n| n.name == ".papyrion"));
    assert!(!tree.iter().any(|n| n.name == ".git"));
}

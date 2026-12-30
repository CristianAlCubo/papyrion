use std::fs;

use papyrion_core::{DomainError, RelPath};
use papyrion_storage::{atomic_write_bytes, LocalStorageBackend};
use tempfile::TempDir;

#[test]
fn create_project_initializes_structure_and_gitignore() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("MyProject");
    let backend = LocalStorageBackend::create_project(&root, "My Project").unwrap();

    assert!(root.join(".papyrion/config.json").is_file());
    assert!(root.join(".gitignore").is_file());
    assert!(root.join("Assets/Images").is_dir());
    assert!(root.join("Assets/Videos").is_dir());
    assert!(root.join("Assets/Audio").is_dir());
    assert!(root.join("Assets/Attachments").is_dir());
    assert!(root.join("Boards").is_dir());
    assert!(root.join("Notes").is_dir());
    assert!(root.join(".papyrion/cache/index.sqlite").is_file());

    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(gitignore.contains(".papyrion/cache/"));
    assert!(gitignore.contains("*.papyrion.tmp"));
    assert!(!gitignore.contains(".papyrion/config.json"));

    // Creating again fails cleanly without overwriting.
    let err = LocalStorageBackend::create_project(&root, "Again")
        .err()
        .unwrap();
    assert!(matches!(err, DomainError::AlreadyExists(_)));

    // Custom .gitignore is never overwritten on open.
    fs::write(root.join(".gitignore"), "# custom\n").unwrap();
    let _reopened = LocalStorageBackend::open_project(&root).unwrap();
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).unwrap(),
        "# custom\n"
    );
    assert_eq!(backend.config().name, "My Project");
}

#[test]
fn atomic_write_preserves_previous_file_on_failure() {
    let tmp = TempDir::new().unwrap();
    let target = tmp.path().join("doc.md");
    atomic_write_bytes(&target, b"original").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"original");

    // Parent path that is actually a regular file cannot be written to.
    let blocker = tmp.path().join("blocker");
    fs::write(&blocker, b"not a dir").unwrap();
    let bad_target = blocker.join("nested.md");
    let res = atomic_write_bytes(&bad_target, b"new");
    assert!(res.is_err());
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(fs::read(&blocker).unwrap(), b"not a dir");

    // No temp files left behind next to target after successful write.
    atomic_write_bytes(&target, b"replaced").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"replaced");
    let leftovers: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".papyrion.tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn optimistic_lock_conflict_preserves_disk_content() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Lock Test").unwrap();
    let doc_path = RelPath::parse("Notes/Lock.md").unwrap();
    let created = backend
        .write_document(&doc_path, "---\ntitle: Lock\n---\n\nv1\n", None)
        .unwrap();
    assert_eq!(created.sha256.len(), 64);

    let err = backend
        .write_document(&doc_path, "v2 external overwrite", Some("deadbeef"))
        .unwrap_err();
    match err {
        DomainError::Conflict {
            expected_sha256,
            actual_sha256,
            ..
        } => {
            assert_eq!(expected_sha256, "deadbeef");
            assert_eq!(actual_sha256, created.sha256);
        }
        other => panic!("expected Conflict, got {other:?}"),
    }
    // Disk content unchanged.
    assert_eq!(
        fs::read_to_string(tmp.path().join("Notes/Lock.md")).unwrap(),
        "---\ntitle: Lock\n---\n\nv1\n"
    );

    // Correct expected hash succeeds.
    let updated = backend
        .write_document(&doc_path, "v2", Some(&created.sha256))
        .unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("Notes/Lock.md")).unwrap(),
        "v2"
    );
    assert_ne!(updated.sha256, created.sha256);
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_rejected_everywhere() {
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new().unwrap();
    let project_root = tmp.path().join("project");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.md"), "outside secret").unwrap();

    let backend = LocalStorageBackend::create_project(&project_root, "Security").unwrap();

    // Symlink file inside project pointing outside.
    symlink(
        outside.join("secret.md"),
        project_root.join("Notes/escape.md"),
    )
    .unwrap();
    let escape = RelPath::parse("Notes/escape.md").unwrap();

    assert!(matches!(
        backend.read_document(&escape),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.write_document(&escape, "overwrite", None),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.read_binary(&escape),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.delete_entry("Notes/escape.md"),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.rename_or_move("Notes/escape.md", "Notes/moved.md", false),
        Err(DomainError::PathOutsideProject(_))
    ));

    // Symlink directory inside project pointing outside.
    symlink(&outside, project_root.join("Linked")).unwrap();
    let inside_linked = RelPath::parse("Linked/new.md").unwrap();
    assert!(matches!(
        backend.write_document(&inside_linked, "pwned", None),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(matches!(
        backend.read_binary(&RelPath::parse("Linked/secret.md").unwrap()),
        Err(DomainError::PathOutsideProject(_))
    ));
    assert!(backend
        .import_asset_bytes(&RelPath::parse("Notes/A.md").unwrap(), "a.png", b"abc")
        .is_ok());

    // Outside file untouched.
    assert_eq!(
        fs::read_to_string(outside.join("secret.md")).unwrap(),
        "outside secret"
    );
}

#[test]
fn rename_or_move_rewrites_references_and_updates_index() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Rename Test").unwrap();

    backend
        .write_document(
            &RelPath::parse("Notes/Old.md").unwrap(),
            "---\ntitle: Old Note\n---\n\n# Old\n",
            None,
        )
        .unwrap();
    backend
        .write_document(
            &RelPath::parse("Notes/Sibling.md").unwrap(),
            "---\ntitle: Sibling\n---\n\nSee [[Old]] and [link](./Old.md).\n\n```md\n[[Old]]\n```\n\nInline `[[Old]]` stays.\n",
            None,
        )
        .unwrap();
    backend
        .write_document(
            &RelPath::parse("Notes/Sub/Nested.md").unwrap(),
            "---\ntitle: Nested\n---\n\nSee [[Notes/Old|Alias]] and [old](../Old.md#Intro).\n",
            None,
        )
        .unwrap();

    let updated = backend
        .rename_or_move("Notes/Old.md", "Research/New.md", true)
        .unwrap();
    assert!(updated.contains(&"Notes/Sibling.md".to_string()));
    assert!(updated.contains(&"Notes/Sub/Nested.md".to_string()));
    assert!(!tmp.path().join("Notes/Old.md").exists());
    assert!(tmp.path().join("Research/New.md").is_file());

    let sibling = fs::read_to_string(tmp.path().join("Notes/Sibling.md")).unwrap();
    assert!(sibling.contains("[[Research/New]]"), "got: {sibling}");
    assert!(sibling.contains("(../Research/New.md)"), "got: {sibling}");
    assert!(sibling.contains("```md\n[[Old]]\n```"));
    assert!(sibling.contains("Inline `[[Old]]` stays."));

    let nested = fs::read_to_string(tmp.path().join("Notes/Sub/Nested.md")).unwrap();
    assert!(nested.contains("[[Research/New|Alias]]"), "got: {nested}");
    assert!(
        nested.contains("(../../Research/New.md#Intro)"),
        "got: {nested}"
    );

    // Index backlinks point at the new path.
    let new_path = RelPath::parse("Research/New.md").unwrap();
    let backlinks = backend.get_document_links(&new_path).unwrap().backlinks;
    let sources: Vec<String> = backlinks.iter().map(|b| b.source_path.clone()).collect();
    assert!(sources.contains(&"Notes/Sibling.md".to_string()));
    assert!(sources.contains(&"Notes/Sub/Nested.md".to_string()));
    let old_links = backend
        .get_document_links(&RelPath::parse("Notes/Sibling.md").unwrap())
        .unwrap();
    assert!(old_links
        .outgoing
        .iter()
        .any(|l| l.target_path.as_deref() == Some("Research/New.md") && !l.is_broken));
    let broken = backend.list_broken_links().unwrap();
    assert!(
        broken.is_empty(),
        "expected no broken links, got {broken:?}"
    );
}

use std::fs;

use chrono::Utc;
use papyrion_core::{RecoveryReason, RecoveryResolution, RelPath, SnapshotKind};
use papyrion_storage::LocalStorageBackend;
use tempfile::TempDir;

#[test]
fn crash_recovery_journal_all_three_resolutions() {
    // 1. restore_recovered
    {
        let tmp = TempDir::new().unwrap();
        let backend = LocalStorageBackend::create_project(tmp.path(), "Recovery").unwrap();
        let doc = RelPath::parse("Notes/Arch.md").unwrap();
        backend
            .write_document(&doc, "---\ntitle: Arch\n---\n\nDisk version\n", None)
            .unwrap();
        let base = backend.read_document(&doc).unwrap().sha256;
        backend
            .write_recovery_journal(
                &doc,
                "---\ntitle: Arch\n---\n\nUnsaved edits!\n",
                Some(&base),
            )
            .unwrap();

        // Simulated restart.
        drop(backend);
        let reopened = LocalStorageBackend::open_project(tmp.path()).unwrap();
        let entries = reopened.scan_recovery_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].reason, RecoveryReason::UnsavedJournal);
        assert_eq!(entries[0].doc_path, "Notes/Arch.md");
        assert!(entries[0].recovered_content.contains("Unsaved edits!"));
        assert_eq!(
            entries[0].disk_content.as_deref(),
            Some("---\ntitle: Arch\n---\n\nDisk version\n")
        );
        assert!(!entries[0].corrupted);

        let resolved = reopened
            .resolve_recovery(&entries[0].id, RecoveryResolution::RestoreRecovered)
            .unwrap();
        assert_eq!(resolved, "Notes/Arch.md");
        assert_eq!(
            fs::read_to_string(tmp.path().join("Notes/Arch.md")).unwrap(),
            "---\ntitle: Arch\n---\n\nUnsaved edits!\n"
        );
        assert!(reopened.scan_recovery_entries().unwrap().is_empty());

        // Disk version preserved as PreRestore snapshot.
        let versions = reopened.list_versions(&doc).unwrap();
        let pre_restore = versions
            .iter()
            .find(|s| s.kind == SnapshotKind::PreRestore)
            .expect("PreRestore snapshot must exist");
        let (_snap, content) = reopened
            .read_version_content(&doc, &pre_restore.id)
            .unwrap();
        assert!(content.contains("Disk version"));
    }

    // 2. keep_disk archives recovered content as Recovery snapshot
    {
        let tmp = TempDir::new().unwrap();
        let backend = LocalStorageBackend::create_project(tmp.path(), "Recovery").unwrap();
        let doc = RelPath::parse("Notes/Arch.md").unwrap();
        backend.write_document(&doc, "disk content", None).unwrap();
        backend
            .write_recovery_journal(&doc, "recovered content", None)
            .unwrap();
        let entries = backend.scan_recovery_entries().unwrap();
        let entry = entries
            .iter()
            .find(|e| e.reason == RecoveryReason::UnsavedJournal)
            .unwrap();
        backend
            .resolve_recovery(&entry.id, RecoveryResolution::KeepDisk)
            .unwrap();
        assert_eq!(
            fs::read_to_string(tmp.path().join("Notes/Arch.md")).unwrap(),
            "disk content"
        );
        let versions = backend.list_versions(&doc).unwrap();
        let recovery = versions
            .iter()
            .find(|s| s.kind == SnapshotKind::Recovery)
            .expect("Recovery snapshot must exist");
        let (_s, content) = backend.read_version_content(&doc, &recovery.id).unwrap();
        assert_eq!(content, "recovered content");
        assert!(!backend
            .scan_recovery_entries()
            .unwrap()
            .iter()
            .any(|e| e.reason == RecoveryReason::UnsavedJournal));
    }

    // 3. save_as_copy leaves original disk file intact and writes a sibling copy
    {
        let tmp = TempDir::new().unwrap();
        let backend = LocalStorageBackend::create_project(tmp.path(), "Recovery").unwrap();
        let doc = RelPath::parse("Notes/Arch.md").unwrap();
        backend.write_document(&doc, "disk content", None).unwrap();
        backend
            .write_recovery_journal(&doc, "recovered content", None)
            .unwrap();
        let entries = backend.scan_recovery_entries().unwrap();
        let entry = entries
            .iter()
            .find(|e| e.reason == RecoveryReason::UnsavedJournal)
            .unwrap();
        let copy_path = backend
            .resolve_recovery(&entry.id, RecoveryResolution::SaveAsCopy)
            .unwrap();
        assert!(copy_path.starts_with("Notes/Arch.recovered-"));
        assert!(copy_path.ends_with(".md"));
        assert_eq!(
            fs::read_to_string(tmp.path().join(&copy_path)).unwrap(),
            "recovered content"
        );
        assert_eq!(
            fs::read_to_string(tmp.path().join("Notes/Arch.md")).unwrap(),
            "disk content"
        );
        assert!(backend.scan_recovery_entries().unwrap().is_empty());
    }
}

#[test]
fn interrupted_write_temp_file_is_detected_and_recoverable() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Interrupted").unwrap();
    let doc = RelPath::parse("Notes/Arch.md").unwrap();
    backend
        .write_document(&doc, "valid disk content", None)
        .unwrap();

    let tmp_file = tmp
        .path()
        .join("Notes/.Arch.md.0123456789abcdef.papyrion.tmp");
    fs::write(&tmp_file, "partially interrupted write content").unwrap();

    let entries = backend.scan_recovery_entries().unwrap();
    let entry = entries
        .iter()
        .find(|e| e.reason == RecoveryReason::InterruptedWrite)
        .expect("interrupted write entry expected");
    assert_eq!(entry.doc_path, "Notes/Arch.md");
    assert_eq!(
        entry.recovered_content,
        "partially interrupted write content"
    );
    assert_eq!(entry.disk_content.as_deref(), Some("valid disk content"));

    backend
        .resolve_recovery(&entry.id, RecoveryResolution::RestoreRecovered)
        .unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("Notes/Arch.md")).unwrap(),
        "partially interrupted write content"
    );
    assert!(!tmp_file.exists());
    assert!(backend
        .scan_recovery_entries()
        .unwrap()
        .iter()
        .all(|e| e.reason != RecoveryReason::InterruptedWrite));

    // Empty/binary leftover temp is quarantined, not surfaced.
    let corrupt_tmp = tmp
        .path()
        .join("Notes/.Other.md.feedfacefeedface.papyrion.tmp");
    fs::write(&corrupt_tmp, [0u8, 159, 146, 150]).unwrap();
    let entries = backend.scan_recovery_entries().unwrap();
    assert!(entries
        .iter()
        .all(|e| e.reason != RecoveryReason::InterruptedWrite));
    assert!(!corrupt_tmp.exists());
    assert!(tmp.path().join(".papyrion/recovery/corrupt").is_dir());
}

#[test]
fn version_history_deduplicates_prunes_and_restores_non_destructively() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Versions").unwrap();
    let doc = RelPath::parse("Notes/Arch.md").unwrap();

    // Configure fast automatic snapshots + retention of 2 auto snapshots.
    let cfg_path = tmp.path().join(".papyrion/config.json");
    let mut cfg: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&cfg_path).unwrap()).unwrap();
    cfg["versionHistory"]["autoIntervalSeconds"] = serde_json::json!(0);
    cfg["versionHistory"]["maxAutoSnapshotsPerDoc"] = serde_json::json!(2);
    fs::write(&cfg_path, serde_json::to_vec_pretty(&cfg).unwrap()).unwrap();
    drop(backend);
    let backend = LocalStorageBackend::open_project(tmp.path()).unwrap();

    // First save creates auto snapshot.
    let first = backend.write_document(&doc, "v1 content", None).unwrap();
    assert!(first.auto_snapshot_created);

    // Saving identical content again does not create a duplicate snapshot.
    let same = backend.write_document(&doc, "v1 content", None).unwrap();
    assert!(!same.auto_snapshot_created);

    // Create an intentional checkpoint at v1 that must survive pruning.
    let checkpoint = backend
        .create_checkpoint(&doc, Some("Before big rewrite"))
        .unwrap();
    assert_eq!(checkpoint.kind, SnapshotKind::Checkpoint);
    assert_eq!(checkpoint.label.as_deref(), Some("Before big rewrite"));

    // Write v2, v3, v4 -> auto snapshots created and pruned to 2.
    backend.write_document(&doc, "v2 content", None).unwrap();
    backend.write_document(&doc, "v3 content", None).unwrap();
    backend
        .write_document(&doc, "v4 current content", None)
        .unwrap();

    let versions = backend.list_versions(&doc).unwrap();
    let autos: Vec<_> = versions
        .iter()
        .filter(|s| s.kind == SnapshotKind::AutoInterval)
        .collect();
    assert_eq!(autos.len(), 2, "auto snapshots must be pruned to max 2");
    assert!(versions
        .iter()
        .any(|s| s.id == checkpoint.id && s.kind == SnapshotKind::Checkpoint));

    // Deduplicated blobs: number of .zst files <= distinct referenced hashes.
    let blob_dir = tmp
        .path()
        .join(".papyrion/versions")
        .join(papyrion_storage::sha256_bytes(doc.as_str().as_bytes()))
        .join("blobs");
    let blob_count = fs::read_dir(&blob_dir).unwrap().count();
    let distinct_hashes: std::collections::HashSet<&str> =
        versions.iter().map(|s| s.content_sha256.as_str()).collect();
    assert!(blob_count <= distinct_hashes.len());

    // Non-destructive restore of checkpoint ("v1 content").
    let restored = backend.restore_version(&doc, &checkpoint.id).unwrap();
    assert_eq!(restored.raw_content, "v1 content");
    assert_eq!(
        fs::read_to_string(tmp.path().join("Notes/Arch.md")).unwrap(),
        "v1 content"
    );

    // Previous current content preserved as PreRestore snapshot.
    let after = backend.list_versions(&doc).unwrap();
    let pre_restore = after
        .iter()
        .find(|s| s.kind == SnapshotKind::PreRestore)
        .expect("PreRestore snapshot must exist after restore");
    let (_, pre_content) = backend.read_version_content(&doc, &pre_restore.id).unwrap();
    assert_eq!(pre_content, "v4 current content");
    assert!(pre_restore
        .label
        .as_deref()
        .unwrap_or_default()
        .contains("Auto-saved before restoring"));
}

#[test]
fn list_versions_orders_newest_first() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Order").unwrap();
    let doc = RelPath::parse("Notes/A.md").unwrap();
    backend.write_document(&doc, "a", None).unwrap();
    let v1 = backend
        .versions()
        .create_snapshot(&doc, SnapshotKind::Checkpoint, Some("first".into()), "a")
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    let v2 = backend
        .versions()
        .create_snapshot(&doc, SnapshotKind::Checkpoint, Some("second".into()), "b")
        .unwrap();
    let _ = Utc::now();
    let list = backend.list_versions(&doc).unwrap();
    let idx1 = list.iter().position(|s| s.id == v1.id).unwrap();
    let idx2 = list.iter().position(|s| s.id == v2.id).unwrap();
    assert!(idx2 < idx1, "newest snapshot should come first");
}

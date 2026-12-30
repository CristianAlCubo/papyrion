use std::collections::BTreeMap;
use std::fs;

use chrono::Utc;
use papyrion_core::{RelPath, SnapshotKind, SyncConflict, SyncConflictKind};
use papyrion_storage::LocalStorageBackend;
use papyrion_sync::state::{BaseFileState, SyncState};
use papyrion_sync::{apply_conflict_resolution, SyncResolutionStrategy};
use tempfile::TempDir;

fn setup() -> (TempDir, LocalStorageBackend, SyncState) {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Conflict Test").unwrap();
    let doc = RelPath::parse("Notes/Shared.md").unwrap();
    backend.write_document(&doc, "base content", None).unwrap();
    let base_sha = backend.read_document(&doc).unwrap().sha256;

    let mut state = SyncState::new("http://localhost:8787", "remote-project");
    let mut base_files = BTreeMap::new();
    base_files.insert(
        "Notes/Shared.md".to_string(),
        BaseFileState {
            sha256: base_sha.clone(),
            size_bytes: 12,
            rev: 1,
        },
    );
    state.base_files = base_files;

    // Local has an edit; remote has a different edit.
    backend
        .write_document(&doc, "local edited content", None)
        .unwrap();
    let local_sha = backend.read_document(&doc).unwrap().sha256;
    state.unresolved_conflicts.push(SyncConflict {
        id: "c1".to_string(),
        path: "Notes/Shared.md".to_string(),
        kind: SyncConflictKind::BothModified,
        base_sha256: Some(base_sha),
        local_sha256: Some(local_sha),
        remote_sha256: Some("remote-sha".to_string()),
        remote_content: Some("remote edited content".to_string()),
        detected_at: Utc::now(),
        resolved: false,
    });
    (tmp, backend, state)
}

#[test]
fn keep_local_keeps_buffer_and_requests_push() {
    let (tmp, backend, mut state) = setup();
    let outcome = apply_conflict_resolution(
        tmp.path(),
        &mut state,
        "c1",
        SyncResolutionStrategy::KeepLocal,
        None,
    )
    .unwrap();
    assert_eq!(outcome.files_to_push, vec!["Notes/Shared.md".to_string()]);
    assert!(outcome.files_to_delete.is_empty());
    assert_eq!(
        backend
            .read_document(&RelPath::parse("Notes/Shared.md").unwrap())
            .unwrap()
            .raw_content,
        "local edited content"
    );
    assert!(state.unresolved_conflicts.is_empty());
}

#[test]
fn keep_remote_snapshots_local_before_replacing() {
    let (tmp, backend, mut state) = setup();
    let outcome = apply_conflict_resolution(
        tmp.path(),
        &mut state,
        "c1",
        SyncResolutionStrategy::KeepRemote,
        None,
    )
    .unwrap();
    assert!(outcome.files_to_push.is_empty());
    let doc = RelPath::parse("Notes/Shared.md").unwrap();
    assert_eq!(
        backend.read_document(&doc).unwrap().raw_content,
        "remote edited content"
    );
    let versions = backend.list_versions(&doc).unwrap();
    let pre = versions
        .iter()
        .find(|s| s.kind == SnapshotKind::PreRestore)
        .expect("PreRestore snapshot must preserve local edits");
    let (_, content) = backend.read_version_content(&doc, &pre.id).unwrap();
    assert_eq!(content, "local edited content");
    assert_eq!(
        state.base_files.get("Notes/Shared.md").unwrap().sha256,
        "remote-sha"
    );
}

#[test]
fn keep_both_keeps_local_and_writes_remote_copy() {
    let (tmp, backend, mut state) = setup();
    let outcome = apply_conflict_resolution(
        tmp.path(),
        &mut state,
        "c1",
        SyncResolutionStrategy::KeepBoth,
        None,
    )
    .unwrap();
    assert!(outcome
        .files_to_push
        .contains(&"Notes/Shared.md".to_string()));
    let copy_path = outcome
        .files_to_push
        .iter()
        .find(|p| p.contains(".conflict-"))
        .cloned()
        .expect("conflict copy path");
    assert_eq!(
        fs::read_to_string(tmp.path().join(&copy_path)).unwrap(),
        "remote edited content"
    );
    assert_eq!(
        backend
            .read_document(&RelPath::parse("Notes/Shared.md").unwrap())
            .unwrap()
            .raw_content,
        "local edited content"
    );
    assert!(state.unresolved_conflicts.is_empty());
}

#[test]
fn manual_merge_snapshots_local_and_writes_merged() {
    let (tmp, backend, mut state) = setup();
    let outcome = apply_conflict_resolution(
        tmp.path(),
        &mut state,
        "c1",
        SyncResolutionStrategy::Manual,
        Some("merged content from both"),
    )
    .unwrap();
    assert_eq!(outcome.files_to_push, vec!["Notes/Shared.md".to_string()]);
    let doc = RelPath::parse("Notes/Shared.md").unwrap();
    assert_eq!(
        backend.read_document(&doc).unwrap().raw_content,
        "merged content from both"
    );
    let versions = backend.list_versions(&doc).unwrap();
    assert!(versions.iter().any(|s| s.kind == SnapshotKind::PreRestore));
}

#[test]
fn keep_local_on_local_deleted_conflict_requests_remote_delete() {
    let (tmp, backend, mut state) = setup();
    let doc = RelPath::parse("Notes/Shared.md").unwrap();
    fs::remove_file(tmp.path().join("Notes/Shared.md")).unwrap();
    state.unresolved_conflicts[0].kind = SyncConflictKind::LocalDeletedRemoteModified;
    state.unresolved_conflicts[0].local_sha256 = None;
    let outcome = apply_conflict_resolution(
        tmp.path(),
        &mut state,
        "c1",
        SyncResolutionStrategy::KeepLocal,
        None,
    )
    .unwrap();
    assert!(outcome.files_to_push.is_empty());
    assert_eq!(outcome.files_to_delete, vec!["Notes/Shared.md".to_string()]);
    // Local file stays absent; ensure backend can still read other paths.
    assert!(backend.read_document(&doc).is_err());
}

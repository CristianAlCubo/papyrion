use std::collections::BTreeMap;

use papyrion_core::{SyncAction, SyncConflictKind};
use papyrion_sync::{compute_three_way_diff, is_excluded_path, FileMeta};

fn meta(sha: &str) -> FileMeta {
    FileMeta {
        sha256: sha.to_string(),
        size_bytes: sha.len() as u64,
    }
}

fn map(entries: &[(&str, &str)]) -> BTreeMap<String, FileMeta> {
    entries
        .iter()
        .map(|(p, s)| (p.to_string(), meta(s)))
        .collect()
}

fn only_decision(
    base: &[(&str, &str)],
    local: &[(&str, &str)],
    remote: &[(&str, &str)],
) -> papyrion_sync::DiffDecision {
    let decisions = compute_three_way_diff(&map(base), &map(local), &map(remote));
    assert_eq!(
        decisions.len(),
        1,
        "expected exactly one decision: {decisions:?}"
    );
    decisions.into_iter().next().unwrap()
}

#[test]
fn case_1_noop_when_local_equals_remote() {
    let d = only_decision(&[("A.md", "h1")], &[("A.md", "h1")], &[("A.md", "h1")]);
    assert_eq!(d.action, SyncAction::NoOp);
    assert!(d.conflict_kind.is_none());

    let d = only_decision(&[], &[("New.md", "h1")], &[("New.md", "h1")]);
    assert_eq!(d.action, SyncAction::NoOp);

    let d = only_decision(&[("Gone.md", "h1")], &[], &[]);
    assert_eq!(d.action, SyncAction::NoOp);
}

#[test]
fn case_2_pull_upsert() {
    let d = only_decision(&[("A.md", "b")], &[("A.md", "b")], &[("A.md", "r")]);
    assert_eq!(d.action, SyncAction::PullUpsert);

    let d = only_decision(&[], &[], &[("Created.md", "r")]);
    assert_eq!(d.action, SyncAction::PullUpsert);
    assert_eq!(d.remote_sha256.as_deref(), Some("r"));
}

#[test]
fn case_3_pull_delete() {
    let d = only_decision(&[("A.md", "b")], &[("A.md", "b")], &[]);
    assert_eq!(d.action, SyncAction::PullDelete);
}

#[test]
fn case_4_push_upsert() {
    let d = only_decision(&[("A.md", "b")], &[("A.md", "l")], &[("A.md", "b")]);
    assert_eq!(d.action, SyncAction::PushUpsert);

    let d = only_decision(&[], &[("New.md", "l")], &[]);
    assert_eq!(d.action, SyncAction::PushUpsert);
}

#[test]
fn case_5_push_delete() {
    let d = only_decision(&[("A.md", "b")], &[], &[("A.md", "b")]);
    assert_eq!(d.action, SyncAction::PushDelete);
}

#[test]
fn case_6_conflict_both_created() {
    let d = only_decision(&[], &[("A.md", "l")], &[("A.md", "r")]);
    assert_eq!(d.action, SyncAction::Conflict);
    assert_eq!(d.conflict_kind, Some(SyncConflictKind::BothCreated));
}

#[test]
fn case_7_conflict_both_modified() {
    let d = only_decision(&[("A.md", "base")], &[("A.md", "l")], &[("A.md", "r")]);
    assert_eq!(d.action, SyncAction::Conflict);
    assert_eq!(d.conflict_kind, Some(SyncConflictKind::BothModified));
}

#[test]
fn case_8_conflict_local_modified_remote_deleted() {
    let d = only_decision(&[("A.md", "base")], &[("A.md", "l")], &[]);
    assert_eq!(d.action, SyncAction::Conflict);
    assert_eq!(
        d.conflict_kind,
        Some(SyncConflictKind::LocalModifiedRemoteDeleted)
    );
}

#[test]
fn case_9_conflict_local_deleted_remote_modified() {
    let d = only_decision(&[("A.md", "base")], &[], &[("A.md", "r")]);
    assert_eq!(d.action, SyncAction::Conflict);
    assert_eq!(
        d.conflict_kind,
        Some(SyncConflictKind::LocalDeletedRemoteModified)
    );
}

#[test]
fn excluded_paths_match_sync_protocol() {
    // Included
    assert!(!is_excluded_path(".papyrion/config.json"));
    assert!(!is_excluded_path(".gitignore"));
    assert!(!is_excluded_path("Notes/A.md"));
    assert!(!is_excluded_path("Boards/D.excalidraw"));
    assert!(!is_excluded_path("Assets/Images/a.png"));
    // Excluded
    for p in [
        ".papyrion/cache/index.sqlite",
        ".papyrion/recovery/x.journal.json",
        ".papyrion/versions/key/index.json",
        ".papyrion/sync/state.json",
        ".papyrion/logs/app.log",
        ".git/HEAD",
        ".git/config",
        "Notes/.A.md.1234567890abcdef.papyrion.tmp",
        "Assets/Images/a.png.papyrion.partial",
        "node_modules/pkg/index.js",
    ] {
        assert!(is_excluded_path(p), "{p} should be excluded");
    }
}

use std::collections::{BTreeMap, BTreeSet};

use papyrion_core::{SyncAction, SyncConflictKind};

use crate::manifest::FileMeta;

/// One deterministic decision from the 3-way manifest diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffDecision {
    pub path: String,
    pub action: SyncAction,
    pub conflict_kind: Option<SyncConflictKind>,
    pub base_sha256: Option<String>,
    pub local_sha256: Option<String>,
    pub remote_sha256: Option<String>,
}

/// Computes the exact 9-case three-way manifest diff from
/// `docs/SYNC_PROTOCOL.md §4`.
///
/// - `base`: files known at last successful sync
/// - `local`: current local filesystem scan
/// - `remote`: current server manifest
pub fn compute_three_way_diff(
    base: &BTreeMap<String, FileMeta>,
    local: &BTreeMap<String, FileMeta>,
    remote: &BTreeMap<String, FileMeta>,
) -> Vec<DiffDecision> {
    let mut paths: BTreeSet<&String> = BTreeSet::new();
    paths.extend(base.keys());
    paths.extend(local.keys());
    paths.extend(remote.keys());

    let mut decisions = Vec::with_capacity(paths.len());
    for path in paths {
        let b = base.get(path).map(|m| m.sha256.as_str());
        let l = local.get(path).map(|m| m.sha256.as_str());
        let r = remote.get(path).map(|m| m.sha256.as_str());

        let (action, conflict_kind) = classify(b, l, r);
        decisions.push(DiffDecision {
            path: path.clone(),
            action,
            conflict_kind,
            base_sha256: b.map(|s| s.to_string()),
            local_sha256: l.map(|s| s.to_string()),
            remote_sha256: r.map(|s| s.to_string()),
        });
    }
    decisions
}

fn classify(
    b: Option<&str>,
    l: Option<&str>,
    r: Option<&str>,
) -> (SyncAction, Option<SyncConflictKind>) {
    // Case 1: local and remote agree (both absent or identical SHA-256).
    if l == r {
        return (SyncAction::NoOp, None);
    }

    // Case 2 & 3: local unchanged relative to base; remote changed/deleted.
    if b == l {
        if r.is_some() {
            // Case 2: B == L and R != B (R exists) -> PullUpsert
            return (SyncAction::PullUpsert, None);
        }
        // Case 3: B == L and R == None -> PullDelete
        return (SyncAction::PullDelete, None);
    }

    // Case 4 & 5: remote unchanged relative to base; local changed/deleted.
    if b == r {
        if l.is_some() {
            // Case 4: B == R and L != B (L exists) -> PushUpsert
            return (SyncAction::PushUpsert, None);
        }
        // Case 5: B == R and L == None -> PushDelete
        return (SyncAction::PushDelete, None);
    }

    // Remaining combinations are divergences.
    match b {
        None => {
            // Case 6: B == None, L != None, R != None, L != R -> both_created
            (SyncAction::Conflict, Some(SyncConflictKind::BothCreated))
        }
        Some(_) => {
            if l.is_some() && r.is_some() {
                // Case 7: B != None, L != B, R != B, L != R (both exist)
                (SyncAction::Conflict, Some(SyncConflictKind::BothModified))
            } else if l.is_some() && r.is_none() {
                // Case 8: B != None, L != B (L exists), R == None
                (
                    SyncAction::Conflict,
                    Some(SyncConflictKind::LocalModifiedRemoteDeleted),
                )
            } else if l.is_none() && r.is_some() {
                // Case 9: B != None, L == None, R != B (R exists)
                (
                    SyncAction::Conflict,
                    Some(SyncConflictKind::LocalDeletedRemoteModified),
                )
            } else {
                // Unreachable because l == r was handled first.
                (SyncAction::NoOp, None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papyrion_core::SyncAction::*;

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

    fn decide(
        base: &[(&str, &str)],
        local: &[(&str, &str)],
        remote: &[(&str, &str)],
    ) -> Vec<DiffDecision> {
        compute_three_way_diff(&map(base), &map(local), &map(remote))
    }

    #[test]
    fn case_1_noop_identical_and_both_absent() {
        // identical hashes
        let d = decide(&[("A.md", "h1")], &[("A.md", "h1")], &[("A.md", "h1")]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].action, NoOp);

        // both created identically (B absent, L == R)
        let d = decide(&[], &[("New.md", "h1")], &[("New.md", "h1")]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].action, NoOp);

        // deleted on both sides (B exists, L & R absent)
        let d = decide(&[("Gone.md", "h1")], &[], &[]);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].action, NoOp);
    }

    #[test]
    fn case_2_pull_upsert_remote_created_or_modified() {
        // B absent, L absent, R exists
        let d = decide(&[], &[], &[("R.md", "r1")]);
        assert_eq!(d[0].action, PullUpsert);
        assert_eq!(d[0].remote_sha256.as_deref(), Some("r1"));

        // B == L == h1, R == h2
        let d = decide(&[("A.md", "h1")], &[("A.md", "h1")], &[("A.md", "h2")]);
        assert_eq!(d[0].action, PullUpsert);
    }

    #[test]
    fn case_3_pull_delete_remote_deleted_local_unchanged() {
        let d = decide(&[("A.md", "h1")], &[("A.md", "h1")], &[]);
        assert_eq!(d[0].action, PullDelete);
    }

    #[test]
    fn case_4_push_upsert_local_created_or_modified() {
        // B absent, L exists, R absent
        let d = decide(&[], &[("L.md", "l1")], &[]);
        assert_eq!(d[0].action, PushUpsert);

        // B == R == h1, L == h2
        let d = decide(&[("A.md", "h1")], &[("A.md", "h2")], &[("A.md", "h1")]);
        assert_eq!(d[0].action, PushUpsert);
    }

    #[test]
    fn case_5_push_delete_local_deleted_remote_unchanged() {
        let d = decide(&[("A.md", "h1")], &[], &[("A.md", "h1")]);
        assert_eq!(d[0].action, PushDelete);
    }

    #[test]
    fn case_6_conflict_both_created() {
        let d = decide(&[], &[("A.md", "l1")], &[("A.md", "r1")]);
        assert_eq!(d[0].action, Conflict);
        assert_eq!(d[0].conflict_kind, Some(SyncConflictKind::BothCreated));
    }

    #[test]
    fn case_7_conflict_both_modified() {
        let d = decide(&[("A.md", "base")], &[("A.md", "l1")], &[("A.md", "r1")]);
        assert_eq!(d[0].action, Conflict);
        assert_eq!(d[0].conflict_kind, Some(SyncConflictKind::BothModified));
    }

    #[test]
    fn case_8_conflict_local_modified_remote_deleted() {
        let d = decide(&[("A.md", "base")], &[("A.md", "l1")], &[]);
        assert_eq!(d[0].action, Conflict);
        assert_eq!(
            d[0].conflict_kind,
            Some(SyncConflictKind::LocalModifiedRemoteDeleted)
        );
    }

    #[test]
    fn case_9_conflict_local_deleted_remote_modified() {
        let d = decide(&[("A.md", "base")], &[], &[("A.md", "r1")]);
        assert_eq!(d[0].action, Conflict);
        assert_eq!(
            d[0].conflict_kind,
            Some(SyncConflictKind::LocalDeletedRemoteModified)
        );
    }

    #[test]
    fn mixed_manifest_decisions_are_sorted_by_path() {
        let d = decide(
            &[("a.md", "b1"), ("c.md", "b2"), ("e.md", "b3")],
            &[("a.md", "b1"), ("c.md", "l2"), ("d.md", "l4")],
            &[("a.md", "r1"), ("c.md", "b2"), ("d.md", "r4")],
        );
        let actions: Vec<(&str, papyrion_core::SyncAction)> =
            d.iter().map(|x| (x.path.as_str(), x.action)).collect();
        assert_eq!(
            actions,
            vec![
                ("a.md", PullUpsert),
                ("c.md", PushUpsert),
                ("d.md", Conflict),
                ("e.md", NoOp), // L absent, R absent -> l == r
            ]
        );
        assert_eq!(d[2].conflict_kind, Some(SyncConflictKind::BothCreated));
    }
}

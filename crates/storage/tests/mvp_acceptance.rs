use std::fs;
use std::time::Instant;

use papyrion_core::{
    FrontmatterPatch, FrontmatterValue, RecoveryResolution, RelPath, SearchQuery, SnapshotKind,
};
use papyrion_storage::LocalStorageBackend;
use tempfile::TempDir;

#[test]
fn ac01_edit_autosave_close_reopen() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "AC01").unwrap();
    let doc = RelPath::parse("Notes/Chapter.md").unwrap();
    let content = "---\ntitle: Chapter One\nstatus: draft\ntags:\n  - book\n---\n\n# Chapter One\n\nAutosaved paragraph.\n";
    backend.write_document(&doc, content, None).unwrap();

    // Simulate closing and reopening the application.
    drop(backend);
    let reopened = LocalStorageBackend::open_project(tmp.path()).unwrap();
    let payload = reopened.read_document(&doc).unwrap();
    assert_eq!(payload.raw_content, content);
    assert_eq!(payload.metadata.title.as_deref(), Some("Chapter One"));
    assert_eq!(payload.metadata.tags, vec!["book".to_string()]);
    assert_eq!(
        payload.body_content.trim_start(),
        "# Chapter One\n\nAutosaved paragraph.\n"
    );
}

#[test]
fn ac02_crash_recovery_after_unexpected_termination() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "AC02").unwrap();
    let doc = RelPath::parse("Notes/Journal.md").unwrap();
    backend.write_document(&doc, "saved on disk", None).unwrap();
    let base = backend.read_document(&doc).unwrap().sha256;

    // Unsaved edits are journaled; app "crashes" without saving.
    backend
        .write_recovery_journal(&doc, "unsaved edit before crash", Some(&base))
        .unwrap();
    drop(backend);

    let reopened = LocalStorageBackend::open_project(tmp.path()).unwrap();
    let entries = reopened.scan_recovery_entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].recovered_content, "unsaved edit before crash");
    assert_eq!(entries[0].disk_content.as_deref(), Some("saved on disk"));
    reopened
        .resolve_recovery(&entries[0].id, RecoveryResolution::RestoreRecovered)
        .unwrap();
    assert_eq!(
        reopened.read_document(&doc).unwrap().raw_content,
        "unsaved edit before crash"
    );
    assert!(reopened.scan_recovery_entries().unwrap().is_empty());
}

#[test]
fn ac03_version_history_inspect_and_non_destructive_restore() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "AC03").unwrap();
    let doc = RelPath::parse("Notes/Draft.md").unwrap();
    backend.write_document(&doc, "version one", None).unwrap();
    let v1 = backend
        .create_checkpoint(&doc, Some("First draft"))
        .unwrap();
    backend
        .write_document(&doc, "version two current", None)
        .unwrap();

    let (snapshot, inspected) = backend.read_version_content(&doc, &v1.id).unwrap();
    assert_eq!(snapshot.kind, SnapshotKind::Checkpoint);
    assert_eq!(inspected, "version one");

    let restored = backend.restore_version(&doc, &v1.id).unwrap();
    assert_eq!(restored.raw_content, "version one");

    let versions = backend.list_versions(&doc).unwrap();
    let pre_restore = versions
        .iter()
        .find(|s| s.kind == SnapshotKind::PreRestore)
        .expect("current version preserved as PreRestore snapshot");
    let (_, preserved) = backend.read_version_content(&doc, &pre_restore.id).unwrap();
    assert_eq!(preserved, "version two current");
}

#[test]
fn ac04_yaml_metadata_edit_preserves_unknown_properties() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "AC04").unwrap();
    let doc = RelPath::parse("Notes/Meta.md").unwrap();
    let original = "---\ntitle: Old Title\nstatus: draft\ntags:\n  - alpha\nauthor:\n  name: Ada\n  orcid: \"0000-0001\"\ncustom_score: 42\npublish: false\nextra_list: [a, b]\n---\n\nBody with $E = mc^2$ and --- horizontal rule.\n\nTrailing line without newline";
    backend.write_document(&doc, original, None).unwrap();

    let patch = FrontmatterPatch::new()
        .set("title", FrontmatterValue::String("New Title".to_string()))
        .set("status", FrontmatterValue::String("published".to_string()))
        .set(
            "tags",
            FrontmatterValue::Array(vec![
                FrontmatterValue::String("alpha".to_string()),
                FrontmatterValue::String("beta".to_string()),
            ]),
        );
    let (patched, body, metadata) = backend
        .patch_document_frontmatter(original, &patch)
        .unwrap();

    // Body byte-for-byte identical.
    let original_body = papyrion_markdown::parse_document_metadata(original).1;
    assert_eq!(body, original_body);
    assert!(patched.ends_with(&original_body));

    // Unknown nested YAML and scalar types preserved (verified via round-trip parse).
    let (reparsed_meta, _) = papyrion_markdown::parse_document_metadata(&patched);
    let custom = |key: &str| {
        reparsed_meta
            .custom_fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    match custom("author") {
        Some(FrontmatterValue::Object(map)) => {
            assert_eq!(
                map.get("name"),
                Some(&FrontmatterValue::String("Ada".to_string()))
            );
            assert_eq!(
                map.get("orcid"),
                Some(&FrontmatterValue::String("0000-0001".to_string()))
            );
        }
        other => panic!("author object not preserved: {other:?}"),
    }
    assert_eq!(custom("custom_score"), Some(FrontmatterValue::Integer(42)));
    assert_eq!(custom("publish"), Some(FrontmatterValue::Bool(false)));
    assert_eq!(
        custom("extra_list"),
        Some(FrontmatterValue::Array(vec![
            FrontmatterValue::String("a".to_string()),
            FrontmatterValue::String("b".to_string()),
        ]))
    );
    assert!(patched.contains("title: New Title"));
    assert!(patched.contains("status: published"));

    // Key ordering preserved: title before author, author before custom_score.
    let title_pos = patched.find("title:").unwrap();
    let author_pos = patched.find("author:").unwrap();
    let score_pos = patched.find("custom_score:").unwrap();
    assert!(title_pos < author_pos && author_pos < score_pos);

    // Persist and re-read: metadata reflects new standard values + custom fields.
    backend.write_document(&doc, &patched, None).unwrap();
    let payload = backend.read_document(&doc).unwrap();
    assert_eq!(payload.metadata.title.as_deref(), Some("New Title"));
    assert_eq!(payload.metadata.status.as_deref(), Some("published"));
    assert_eq!(
        payload.metadata.tags,
        vec!["alpha".to_string(), "beta".to_string()]
    );
    assert!(metadata.custom_fields.iter().any(|(k, _)| k == "author"));
    assert!(metadata
        .custom_fields
        .iter()
        .any(|(k, v)| k == "custom_score" && matches!(v, FrontmatterValue::Integer(42))));
    assert!(metadata
        .custom_fields
        .iter()
        .any(|(k, v)| k == "publish" && matches!(v, FrontmatterValue::Bool(false))));

    // Malformed frontmatter is rejected without destructive patch.
    let malformed = "---\ntitle: [unterminated\n---\n\nbody";
    let (meta, _body) = papyrion_markdown::parse_document_metadata(malformed);
    assert!(meta.parse_error.is_some());
    let err = backend
        .patch_document_frontmatter(
            malformed,
            &FrontmatterPatch::new().set("status", FrontmatterValue::String("x".into())),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        papyrion_core::DomainError::InvalidFrontmatter(_)
    ));
}

#[test]
fn ac10_failed_operations_never_silently_overwrite_data() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "AC10").unwrap();
    let doc = RelPath::parse("Notes/Safe.md").unwrap();
    let v1 = backend
        .write_document(&doc, "original user data", None)
        .unwrap();

    // Stale optimistic lock fails and disk stays intact.
    let err = backend
        .write_document(&doc, "stale overwrite", Some("0000deadbeef"))
        .unwrap_err();
    assert!(matches!(err, papyrion_core::DomainError::Conflict { .. }));
    assert_eq!(
        fs::read_to_string(tmp.path().join("Notes/Safe.md")).unwrap(),
        "original user data"
    );

    // Recovery conflict also archives disk version before changing anything.
    backend
        .write_recovery_journal(&doc, "recovered alternative", Some(&v1.sha256))
        .unwrap();
    let entries = backend.scan_recovery_entries().unwrap();
    backend
        .resolve_recovery(&entries[0].id, RecoveryResolution::RestoreRecovered)
        .unwrap();
    assert_eq!(
        fs::read_to_string(tmp.path().join("Notes/Safe.md")).unwrap(),
        "recovered alternative"
    );
    let versions = backend.list_versions(&doc).unwrap();
    let pre = versions
        .iter()
        .find(|s| s.kind == SnapshotKind::PreRestore)
        .expect("PreRestore snapshot must preserve overwritten data");
    let (_, preserved) = backend.read_version_content(&doc, &pre.id).unwrap();
    assert_eq!(preserved, "original user data");
}

#[test]
fn performance_smoke_large_project_and_long_document() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Perf").unwrap();
    drop(backend);

    // Generate 1,000 Markdown files with YAML metadata & inter-note links.
    let notes_dir = tmp.path().join("Notes");
    fs::create_dir_all(&notes_dir).unwrap();
    for i in 0..1000usize {
        let next = (i + 1) % 1000;
        let content = format!(
            "---\ntitle: Performance Note {i}\nstatus: {status}\ntags:\n  - perf\n  - batch\ncustom_group: {group}\n---\n\n# Note {i}\n\nSearchable benchmark content for note {i} referencing [[Performance Note {next}]].\n\nSome additional prose about distributed systems indexing.\n",
            status = if i % 2 == 0 { "published" } else { "draft" },
            group = i % 10,
        );
        fs::write(notes_dir.join(format!("Performance Note {i}.md")), content).unwrap();
    }

    let backend = LocalStorageBackend::open_project(tmp.path()).unwrap();
    let start = Instant::now();
    let indexed = backend.rebuild_project_index().unwrap();
    let index_elapsed = start.elapsed();
    assert_eq!(indexed.indexed_docs, 1000);
    assert!(
        index_elapsed.as_millis() < 5000,
        "indexing 1000 notes took {:?} (budget 5s debug)",
        index_elapsed
    );

    let search_start = Instant::now();
    let hits = backend
        .search(&SearchQuery {
            text: "benchmark distributed".to_string(),
            filter: None,
            limit: Some(20),
        })
        .unwrap();
    let search_elapsed = search_start.elapsed();
    assert!(!hits.is_empty());
    assert!(
        search_elapsed.as_millis() < 100,
        "FTS search took {:?} (budget 100ms)",
        search_elapsed
    );

    // Parse and round-trip a 150 KB Markdown document.
    let mut long_body =
        String::from("---\ntitle: Long Document\nauthor:\n  name: Ada\n---\n\n# Long\n\n");
    while long_body.len() < 150 * 1024 {
        long_body.push_str("This is a paragraph with **bold**, *italic*, `code`, $E=mc^2$, and a [link](Notes/Other.md).\n\n");
    }
    let parse_start = Instant::now();
    let (meta, body) = papyrion_markdown::parse_document_metadata(&long_body);
    let patch = FrontmatterPatch::new().set("title", FrontmatterValue::String("Updated".into()));
    let patched = papyrion_markdown::patch_frontmatter(&long_body, &patch).unwrap();
    let parse_elapsed = parse_start.elapsed();
    assert_eq!(meta.title.as_deref(), Some("Long Document"));
    assert!(patched.contains("Updated"));
    assert!(body.len() > 140 * 1024);
    assert!(
        parse_elapsed.as_millis() < 100,
        "150KB parse+roundtrip took {:?} (budget 100ms)",
        parse_elapsed
    );
}

use std::fs;

use papyrion_core::{CustomPropertyFilter, RelPath, SearchFilter, SearchQuery};
use papyrion_storage::LocalStorageBackend;
use tempfile::TempDir;

fn seed_project(tmp: &TempDir) -> LocalStorageBackend {
    let backend = LocalStorageBackend::create_project(tmp.path(), "Index Test").unwrap();
    for i in 1..=20 {
        let path = RelPath::parse(&format!("Notes/Note {i:02}.md")).unwrap();
        let tag = if i % 2 == 0 {
            "architecture"
        } else {
            "journal"
        };
        let status = if i % 3 == 0 { "published" } else { "draft" };
        let priority = if i % 4 == 0 { "high" } else { "low" };
        let link = if i == 1 {
            "\nLinks to [[Note 02]] and [[Missing Target]] and `[[Code Span Link]]`.\n\n```md\n[[Fenced Link]]\n```\n"
        } else if i == 2 {
            "\nSee [[Note 01#Intro|First Note]] and [relative](./Note%2003.md).\n"
        } else {
            "\nSome body content about topic number and C++ systems design.\n"
        };
        let raw = format!(
            "---\ntitle: Note Title {i:02}\ncreated: 2026-12-01\nupdated: 2026-12-{:02}\nstatus: {status}\ntags:\n  - {tag}\n  - common\ncustom_priority: {priority}\n---\n\n# Heading {i}\n\nSearchable architecture prose in note {i}.{link}",
            (i % 20) + 1
        );
        backend.write_document(&path, &raw, None).unwrap();
    }
    backend
}

#[test]
fn full_text_metadata_filters_backlinks_and_broken_links() {
    let tmp = TempDir::new().unwrap();
    let backend = seed_project(&tmp);

    // Full-text search
    let hits = backend
        .search(&SearchQuery {
            text: "architecture".to_string(),
            filter: None,
            limit: None,
        })
        .unwrap();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.project_id == backend.config().id));
    assert!(hits
        .iter()
        .all(|h| h.project_name == "Index Test" && !h.excerpt.is_empty()));

    // Tag filter (all specified tags must match)
    let hits = backend
        .search(&SearchQuery {
            text: "architecture".to_string(),
            filter: Some(SearchFilter {
                tags: Some(vec!["architecture".to_string(), "common".to_string()]),
                ..Default::default()
            }),
            limit: None,
        })
        .unwrap();
    assert_eq!(hits.len(), 10);
    for hit in &hits {
        assert!(hit.tags.contains(&"architecture".to_string()));
        assert!(hit.tags.contains(&"common".to_string()));
    }

    // Status filter
    let hits = backend
        .search(&SearchQuery {
            text: String::new(),
            filter: Some(SearchFilter {
                status: Some("published".to_string()),
                ..Default::default()
            }),
            limit: None,
        })
        .unwrap();
    assert_eq!(hits.len(), 6);
    assert!(hits
        .iter()
        .all(|h| h.status.as_deref() == Some("published")));

    // Custom property filter
    let hits = backend
        .search(&SearchQuery {
            text: String::new(),
            filter: Some(SearchFilter {
                custom_property: Some(CustomPropertyFilter {
                    key: "custom_priority".to_string(),
                    value: "high".to_string(),
                }),
                ..Default::default()
            }),
            limit: None,
        })
        .unwrap();
    assert_eq!(hits.len(), 5);
    assert!(hits.iter().all(|h| h.tags.contains(&"common".to_string())));

    // Date filter
    let hits = backend
        .search(&SearchQuery {
            text: String::new(),
            filter: Some(SearchFilter {
                updated_after: Some("2026-12-15".to_string()),
                ..Default::default()
            }),
            limit: None,
        })
        .unwrap();
    assert!(!hits.is_empty());

    // Backlinks for Note 02: includes Note 01.
    let note2 = RelPath::parse("Notes/Note 02.md").unwrap();
    let backlinks = backend.get_document_links(&note2).unwrap().backlinks;
    assert!(backlinks
        .iter()
        .any(|b| b.source_path == "Notes/Note 01.md" && b.line > 0));
    // Note 02 outgoing link to Note 01 resolves.
    let links2 = backend.get_document_links(&note2).unwrap();
    assert!(links2
        .outgoing
        .iter()
        .any(|l| l.target_path.as_deref() == Some("Notes/Note 01.md") && !l.is_broken));

    // Broken links: [[Missing Target]] detected, code spans/fences ignored.
    let broken = backend.list_broken_links().unwrap();
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].raw_text, "[[Missing Target]]");
    assert_eq!(broken[0].source_path, "Notes/Note 01.md");

    // Facets and completions.
    let facets = backend.list_metadata_facets().unwrap();
    assert!(facets.tags.contains(&"architecture".to_string()));
    assert!(facets.statuses.contains(&"published".to_string()));
    assert!(facets.custom_keys.contains(&"custom_priority".to_string()));
    let completions = backend.list_note_completions("Note 1").unwrap();
    assert!(!completions.is_empty());
    assert!(completions[0].title.contains("Note Title 1"));
}

#[test]
fn special_characters_in_search_never_crash() {
    let tmp = TempDir::new().unwrap();
    let backend = seed_project(&tmp);
    for query in [
        "C++",
        "foo-bar",
        "\"quotes\"",
        "a*b:c",
        "OR",
        "NEAR(",
        "():*",
        "+++",
        "100%",
    ] {
        let res = backend.search(&SearchQuery {
            text: query.to_string(),
            filter: None,
            limit: None,
        });
        assert!(res.is_ok(), "query {query:?} failed: {res:?}");
    }
}

#[test]
fn deleting_and_recreating_referenced_note_updates_broken_links_and_backlinks() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Links").unwrap();
    let target = RelPath::parse("Notes/Target.md").unwrap();
    let source = RelPath::parse("Notes/Source.md").unwrap();
    backend
        .write_document(&target, "---\ntitle: Target\n---\n\n# Target\n", None)
        .unwrap();
    backend
        .write_document(
            &source,
            "---\ntitle: Source\n---\n\nRefers to [[Target]] and [t](./Target.md).\n",
            None,
        )
        .unwrap();
    assert!(backend.list_broken_links().unwrap().is_empty());
    assert_eq!(
        backend.get_document_links(&target).unwrap().backlinks.len(),
        2
    );

    backend.delete_entry("Notes/Target.md").unwrap();
    let broken = backend.list_broken_links().unwrap();
    assert_eq!(broken.len(), 2);
    assert!(broken.iter().all(|b| b.source_path == "Notes/Source.md"));

    backend
        .write_document(
            &target,
            "---\ntitle: Target\n---\n\n# Target recreated\n",
            None,
        )
        .unwrap();
    assert!(backend.list_broken_links().unwrap().is_empty());
    let backlinks = backend.get_document_links(&target).unwrap().backlinks;
    assert_eq!(backlinks.len(), 2);
    assert!(backlinks.iter().all(|b| b.source_path == "Notes/Source.md"));
}

#[test]
fn multi_project_search_fans_out_and_merges_ranked_hits() {
    let tmp_a = TempDir::new().unwrap();
    let tmp_b = TempDir::new().unwrap();
    let backend_a = seed_project(&tmp_a);
    let backend_b = LocalStorageBackend::create_project(tmp_b.path(), "Second Project").unwrap();
    backend_b
        .write_document(
            &RelPath::parse("Research/Deep.md").unwrap(),
            "---\ntitle: Deep Architecture\nstatus: published\ntags:\n  - architecture\n---\n\nArchitecture architecture architecture deep dive.\n",
            None,
        )
        .unwrap();

    let query = SearchQuery {
        text: "architecture".to_string(),
        filter: None,
        limit: Some(100),
    };
    let mut merged = backend_a.search(&query).unwrap();
    merged.extend(backend_b.search(&query).unwrap());
    merged.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.path.cmp(&b.path))
    });
    assert!(merged.iter().any(|h| h.project_name == "Index Test"));
    assert!(merged.iter().any(|h| h.project_name == "Second Project"));
    // Highest-ranked merged hit should come from the project with denser matches.
    assert_eq!(merged[0].project_name, "Second Project");
}

#[test]
fn deleting_index_sqlite_rebuilds_identical_results() {
    let tmp = TempDir::new().unwrap();
    let backend = seed_project(&tmp);

    let first_hits = backend
        .search(&SearchQuery {
            text: "architecture".to_string(),
            filter: None,
            limit: None,
        })
        .unwrap();
    let first_backlinks = backend
        .get_document_links(&RelPath::parse("Notes/Note 02.md").unwrap())
        .unwrap()
        .backlinks;
    let first_broken = backend.list_broken_links().unwrap();
    drop(backend);

    // Delete disposable cache files.
    let cache_dir = tmp.path().join(".papyrion/cache");
    for entry in fs::read_dir(&cache_dir).unwrap().flatten() {
        let path = entry.path();
        if path
            .file_name()
            .map(|n| n.to_string_lossy().starts_with("index.sqlite"))
            .unwrap_or(false)
        {
            let _ = fs::remove_file(path);
        }
    }
    assert!(!cache_dir.join("index.sqlite").exists());

    // Reopen -> automatic full rebuild.
    let reopened = LocalStorageBackend::open_project(tmp.path()).unwrap();
    let second_hits = reopened
        .search(&SearchQuery {
            text: "architecture".to_string(),
            filter: None,
            limit: None,
        })
        .unwrap();
    let second_backlinks = reopened
        .get_document_links(&RelPath::parse("Notes/Note 02.md").unwrap())
        .unwrap()
        .backlinks;
    let second_broken = reopened.list_broken_links().unwrap();

    assert_eq!(
        first_hits.iter().map(|h| &h.path).collect::<Vec<_>>(),
        second_hits.iter().map(|h| &h.path).collect::<Vec<_>>()
    );
    assert_eq!(first_backlinks, second_backlinks);
    assert_eq!(first_broken, second_broken);
    assert_eq!(reopened.rebuild_project_index().unwrap().indexed_docs, 20);
}

#[test]
fn create_note_names_file_after_title_without_overwriting() {
    let tmp = TempDir::new().unwrap();
    let backend = LocalStorageBackend::create_project(tmp.path(), "Naming").unwrap();

    let first = backend.create_note("Research", "¿Qué es Fourier?").unwrap();
    assert_eq!(first.path, "Research/que_es_fourier.md");
    assert_eq!(first.metadata.title.as_deref(), Some("¿Qué es Fourier?"));

    let second = backend.create_note("Research", "Que es fourier").unwrap();
    assert_eq!(second.path, "Research/que_es_fourier_2.md");
    assert_eq!(
        backend.create_note("", "Root note").unwrap().path,
        "root_note.md"
    );

    assert!(backend.create_note("", "   ").is_err());
    assert!(backend.create_note("../outside", "Escape").is_err());
}

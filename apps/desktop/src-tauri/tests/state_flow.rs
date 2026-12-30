use papyrion_core::{FrontmatterPatch, FrontmatterValue, RecoveryResolution};
use papyrion_desktop::state::DesktopState;
use tempfile::TempDir;

fn find_node<'a>(
    nodes: &'a [papyrion_core::FileNode],
    path: &str,
) -> Option<&'a papyrion_core::FileNode> {
    for node in nodes {
        if node.path == path {
            return Some(node);
        }
        if let Some(children) = &node.children {
            if let Some(found) = find_node(children, path) {
                return Some(found);
            }
        }
    }
    None
}

#[test]
fn project_creation_tree_document_rename_delete_flow() {
    let tmp = TempDir::new().expect("temp dir");
    let config_dir = tmp.path().join("config");
    let project_root = tmp.path().join("MyNotes");
    let state = DesktopState::new(&config_dir).expect("state");

    assert!(state.list_projects().expect("list projects").is_empty());

    let summary = state
        .create_local_project("My Notes", project_root.to_str().expect("utf8 path"))
        .expect("create project");
    assert_eq!(summary.name, "My Notes");
    assert_eq!(summary.mode, papyrion_core::ProjectMode::Local);
    assert_counts(&state, &summary.id);

    let projects = state.list_projects().expect("list projects");
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].id, summary.id);

    let doc = state
        .create_document(&summary.id, "Notes/Hello.md", Some("Hello World"))
        .expect("create document");
    assert_eq!(doc.path, "Notes/Hello.md");
    assert!(doc.raw_content.contains("title: Hello World"));
    assert_eq!(doc.metadata.title.as_deref(), Some("Hello World"));

    let folder = state
        .create_folder(&summary.id, "Notes/Sub")
        .expect("create folder");
    assert_eq!(folder.kind, papyrion_core::FileKind::Folder);

    let tree = state.list_project_tree(&summary.id).expect("tree");
    assert!(find_node(&tree, "Notes/Hello.md").is_some());
    assert!(find_node(&tree, "Notes/Sub").is_some());
    // Internal `.papyrion` must never be exposed in the public tree.
    assert!(find_node(&tree, ".papyrion").is_none());

    let moved = state
        .rename_or_move_entry(&summary.id, "Notes/Hello.md", "Notes/Sub/Renamed.md", true)
        .expect("rename");
    assert!(moved.updated_referencing_files.is_empty());

    let tree = state
        .list_project_tree(&summary.id)
        .expect("tree after rename");
    assert!(find_node(&tree, "Notes/Hello.md").is_none());
    assert!(find_node(&tree, "Notes/Sub/Renamed.md").is_some());

    let read = state
        .read_document(&summary.id, "Notes/Sub/Renamed.md")
        .expect("read renamed");
    assert_eq!(read.metadata.title.as_deref(), Some("Hello World"));

    state
        .delete_entry(&summary.id, "Notes/Sub/Renamed.md")
        .expect("delete");
    let tree = state
        .list_project_tree(&summary.id)
        .expect("tree after delete");
    assert!(find_node(&tree, "Notes/Sub/Renamed.md").is_none());

    // Removing from the registry never deletes files on disk.
    state
        .remove_project_from_registry(&summary.id)
        .expect("remove from registry");
    assert!(state.list_projects().expect("list projects").is_empty());
    assert!(project_root.join("Notes/Sub").is_dir());
    assert!(project_root.join(".papyrion/config.json").is_file());
}

fn assert_counts(state: &DesktopState, project_id: &str) {
    let tree = state.list_project_tree(project_id).expect("tree");
    assert!(find_node(&tree, "Notes").is_some());
    assert!(find_node(&tree, "Boards").is_some());
    assert!(find_node(&tree, "Assets").is_some());
}

#[test]
fn document_write_conflict_frontmatter_recovery_and_settings() {
    let tmp = TempDir::new().expect("temp dir");
    let state = DesktopState::new(&tmp.path().join("config")).expect("state");
    let summary = state
        .create_local_project("Flow", tmp.path().join("Flow").to_str().expect("path"))
        .expect("create project");

    let doc = state
        .create_document(&summary.id, "Notes/Frontmatter.md", Some("Original"))
        .expect("create doc");

    // Round-trip frontmatter patch preserves the unknown custom key order.
    let raw_with_custom = format!(
        "---\ntitle: Original\ncustom_score: 42\nauthor:\n  name: Ada\n---\n\n{}",
        doc.body_content
    );
    let patch = FrontmatterPatch {
        set: vec![
            (
                "title".to_string(),
                FrontmatterValue::String("Updated".to_string()),
            ),
            (
                "tags".to_string(),
                FrontmatterValue::Array(vec![FrontmatterValue::String("rust".to_string())]),
            ),
        ],
        remove: vec![],
    };
    let patched = state
        .patch_document_frontmatter(&raw_with_custom, &patch)
        .expect("patch frontmatter");
    assert!(patched.raw_content.contains("custom_score: 42"));
    assert!(patched.raw_content.contains("name: Ada"));
    assert!(patched.raw_content.contains("title: Updated"));
    assert_eq!(patched.metadata.title.as_deref(), Some("Updated"));
    assert_eq!(patched.metadata.tags, vec!["rust".to_string()]);

    // Optimistic concurrency catches stale sha.
    let save = state
        .write_document(
            &summary.id,
            "Notes/Frontmatter.md",
            "---\ntitle: Original\n---\n\nv1\n",
            Some(&doc.sha256),
        )
        .expect("first write");
    let err = state
        .write_document(
            &summary.id,
            "Notes/Frontmatter.md",
            "stale",
            Some(&doc.sha256),
        )
        .expect_err("stale sha must fail");
    assert!(matches!(err, papyrion_core::DomainError::Conflict { .. }));
    let current = state
        .read_document(&summary.id, "Notes/Frontmatter.md")
        .expect("read");
    assert_eq!(current.sha256, save.sha256);

    // Recovery journal round-trip and resolution.
    state
        .write_recovery_journal(
            &summary.id,
            "Notes/Frontmatter.md",
            "---\ntitle: Recovered\n---\n\nrecovered\n",
            Some(&save.sha256),
        )
        .expect("write journal");
    let entries = state
        .scan_recovery_entries(&summary.id)
        .expect("scan entries");
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry.doc_path, "Notes/Frontmatter.md");
    let resolved = state
        .resolve_recovery(&summary.id, &entry.id, RecoveryResolution::KeepDisk)
        .expect("resolve recovery");
    assert_eq!(resolved.resolved_path, "Notes/Frontmatter.md");
    let entries = state
        .scan_recovery_entries(&summary.id)
        .expect("scan after resolve");
    assert!(entries.is_empty());

    // Settings persist through the app config dir.
    let mut settings = state.get_app_settings().expect("get settings");
    assert_eq!(settings.theme, papyrion_core::ThemeMode::Dark);
    settings.theme = papyrion_core::ThemeMode::Light;
    settings.reading.font_size_px = 21;
    let saved = state.save_app_settings(settings).expect("save settings");
    assert_eq!(saved.theme, papyrion_core::ThemeMode::Light);
    assert_eq!(saved.reading.font_size_px, 21);
    let reloaded = state.get_app_settings().expect("get settings again");
    assert_eq!(reloaded.reading.font_size_px, 21);

    // Close-confirmation flag starts false and can be marked.
    assert!(!state.is_close_confirmed());
    state.mark_close_confirmed();
    assert!(state.is_close_confirmed());
}

#[test]
fn opening_existing_folder_adopts_project_and_reuses_registry() {
    let tmp = TempDir::new().expect("temp dir");
    let state = DesktopState::new(&tmp.path().join("config")).expect("state");
    let root = tmp.path().join("PlainFolder");
    std::fs::create_dir_all(&root).expect("mkdir");

    let opened = state
        .open_local_project(root.to_str().expect("path"))
        .expect("open folder");
    assert_eq!(opened.mode, papyrion_core::ProjectMode::Local);
    assert!(root.join(".papyrion/config.json").is_file());

    let reopened = state
        .open_local_project(root.to_str().expect("path"))
        .expect("reopen folder");
    assert_eq!(reopened.id, opened.id);
    assert_eq!(state.list_projects().expect("projects").len(), 1);
}

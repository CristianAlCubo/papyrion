use chrono::{TimeZone, Utc};
use papyrion_core::*;
use serde_json::json;

#[test]
fn project_config_roundtrip_is_camel_case() {
    let cfg = ProjectConfig::new(
        "p1",
        "My Project",
        Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap(),
    );
    let value = serde_json::to_value(&cfg).unwrap();
    assert_eq!(value["schemaVersion"], 1);
    assert_eq!(value["assetsDir"], "Assets");
    assert_eq!(value["boardsDir"], "Boards");
    assert_eq!(value["defaultStatus"], "draft");
    assert_eq!(value["versionHistory"]["autoIntervalSeconds"], 300);
    assert_eq!(value["versionHistory"]["maxAutoSnapshotsPerDoc"], 30);
    assert_eq!(
        value["versionHistory"]["maxStorageBytesPerProject"],
        104857600u64
    );
    let back: ProjectConfig = serde_json::from_value(value).unwrap();
    assert_eq!(back, cfg);
}

#[test]
fn document_metadata_roundtrip() {
    let mut custom = indexmap::IndexMap::new();
    custom.insert(
        "author".to_string(),
        FrontmatterValue::Object(indexmap::IndexMap::from([(
            "name".to_string(),
            FrontmatterValue::String("Ada".to_string()),
        )])),
    );
    let meta = DocumentMetadata {
        id: Some("0194b8c0-7a12-7c41-9f31-8a1e5d3a0001".to_string()),
        title: Some("Architecture".to_string()),
        description: Some("Notes".to_string()),
        created: Some("2026-12-18".to_string()),
        updated: Some("2026-12-18".to_string()),
        tags: vec!["rust".to_string(), "docs".to_string()],
        status: Some("draft".to_string()),
        custom_fields: vec![("author".to_string(), FrontmatterValue::Object(custom))],
        parse_error: None,
    };
    let value = serde_json::to_value(&meta).unwrap();
    assert_eq!(value["title"], "Architecture");
    assert!(value.get("customFields").is_some());
    assert!(value.get("parseError").is_none());
    let back: DocumentMetadata = serde_json::from_value(value).unwrap();
    assert_eq!(back, meta);
}

#[test]
fn recovery_and_versions_roundtrip() {
    let snap = VersionSnapshot {
        id: "s1".to_string(),
        doc_path: "Notes/A.md".to_string(),
        kind: SnapshotKind::PreRestore,
        label: Some("before".to_string()),
        content_sha256: "abc".to_string(),
        byte_size: 12,
        created_at: Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap(),
    };
    let value = serde_json::to_value(&snap).unwrap();
    assert_eq!(value["docPath"], "Notes/A.md");
    assert_eq!(value["kind"], "pre_restore");
    assert_eq!(value["contentSha256"], "abc");
    assert_eq!(value["byteSize"], 12);
    let back: VersionSnapshot = serde_json::from_value(value).unwrap();
    assert_eq!(back, snap);

    let entry = RecoveryEntry {
        id: "h".to_string(),
        project_id: "p".to_string(),
        doc_path: "Notes/A.md".to_string(),
        reason: RecoveryReason::InterruptedWrite,
        base_sha256: None,
        recovered_sha256: "r".to_string(),
        disk_sha256: None,
        updated_at: Utc.with_ymd_and_hms(2026, 12, 18, 12, 0, 0).unwrap(),
        recovered_content: "x".to_string(),
        disk_content: None,
        corrupted: false,
    };
    let value = serde_json::to_value(&entry).unwrap();
    assert_eq!(value["reason"], "interrupted_write");
    assert_eq!(value["recoveredSha256"], "r");
    let back: RecoveryEntry = serde_json::from_value(value).unwrap();
    assert_eq!(back, entry);

    assert_eq!(
        serde_json::to_string(&RecoveryResolution::RestoreRecovered).unwrap(),
        "\"restore_recovered\""
    );
    assert_eq!(
        serde_json::to_string(&RecoveryResolution::KeepDisk).unwrap(),
        "\"keep_disk\""
    );
    assert_eq!(
        serde_json::to_string(&RecoveryResolution::SaveAsCopy).unwrap(),
        "\"save_as_copy\""
    );
    assert_eq!(
        serde_json::to_string(&SnapshotKind::AutoInterval).unwrap(),
        "\"auto_interval\""
    );
}

#[test]
fn export_request_roundtrip() {
    let req = ExportRequest {
        project_id: "p1".to_string(),
        doc_path: Some("Notes/A.md".to_string()),
        format: ExportFormat::Pdf,
        output_path: "/tmp/out.pdf".to_string(),
        pdf: Some(PdfLayoutOptions {
            paper_size: PaperSize::Letter,
            orientation: PageOrientation::Landscape,
            margin_top_mm: 25.0,
            margin_right_mm: 15.0,
            margin_bottom_mm: 25.0,
            margin_left_mm: 15.0,
            include_header_footer: true,
        }),
        html: None,
        markdown: None,
        project_zip: None,
    };
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["projectId"], "p1");
    assert_eq!(value["docPath"], "Notes/A.md");
    assert_eq!(value["format"], "pdf");
    assert_eq!(value["outputPath"], "/tmp/out.pdf");
    assert_eq!(value["pdf"]["paperSize"], "Letter");
    assert_eq!(value["pdf"]["orientation"], "landscape");
    assert_eq!(value["pdf"]["marginTopMm"], 25.0);
    let back: ExportRequest = serde_json::from_value(value).unwrap();
    assert_eq!(back, req);

    assert_eq!(
        serde_json::to_string(&ExportFormat::ProjectZip).unwrap(),
        "\"project_zip\""
    );
    assert_eq!(serde_json::to_string(&PaperSize::A4).unwrap(), "\"A4\"");
    assert_eq!(
        serde_json::to_string(&PaperSize::Legal).unwrap(),
        "\"Legal\""
    );
}

#[test]
fn app_settings_roundtrip() {
    let settings = AppSettings::default();
    let value = serde_json::to_value(&settings).unwrap();
    assert_eq!(value["language"], "en");
    assert_eq!(value["theme"], "dark");
    assert_eq!(value["uiZoom"], 1.0);
    assert_eq!(value["autosaveDebounceMs"], 1000);
    assert_eq!(value["sidebarWidthPx"], 250);
    assert_eq!(value["inspectorWidthPx"], 290);
    assert_eq!(value["reading"]["fontFamily"], "newsreader");
    assert_eq!(value["reading"]["fontSizePx"], 17);
    assert_eq!(value["reading"]["contentWidthPx"], 740);
    assert_eq!(value["reading"]["codeTheme"], "match-ui");
    assert!(value.get("chromiumPath").is_none());
    let back: AppSettings = serde_json::from_value(value).unwrap();
    assert_eq!(back, settings);

    assert_eq!(
        serde_json::to_string(&ThemeMode::Light).unwrap(),
        "\"light\""
    );
    assert_eq!(
        serde_json::to_string(&ReadingFontFamily::IbmPlexMono).unwrap(),
        "\"ibm-plex-mono\""
    );
    assert_eq!(
        serde_json::to_string(&ReadingFontFamily::Newsreader).unwrap(),
        "\"newsreader\""
    );
    assert_eq!(
        serde_json::to_string(&ReadingFontFamily::Literata).unwrap(),
        "\"literata\""
    );
    assert_eq!(
        serde_json::to_string(&ReadingFontFamily::InstrumentSans).unwrap(),
        "\"instrument-sans\""
    );
    assert_eq!(
        serde_json::to_string(&ReadingFontFamily::JetBrainsMono).unwrap(),
        "\"jetbrains-mono\""
    );
    assert_eq!(
        serde_json::to_string(&CodeBlockTheme::EditorialLight).unwrap(),
        "\"editorial-light\""
    );
}

#[test]
fn api_error_roundtrip() {
    let err = ApiError::from(DomainError::Conflict {
        path: "Notes/A.md".to_string(),
        expected_sha256: "a".to_string(),
        actual_sha256: "b".to_string(),
    });
    let value = serde_json::to_value(&err).unwrap();
    assert_eq!(value["code"], "CONFLICT");
    assert_eq!(value["retryable"], false);
    assert_eq!(value["details"]["expectedSha256"], "a");
    assert_eq!(value["details"]["actualSha256"], "b");
    let back: ApiError = serde_json::from_value(value).unwrap();
    assert_eq!(back, err);

    let invalid =
        serde_json::to_value(ApiError::new(ErrorCode::ValidationError, "bad", false)).unwrap();
    assert_eq!(
        invalid,
        json!({"code": "VALIDATION_ERROR", "message": "bad", "retryable": false})
    );
}

#[test]
fn search_and_sync_contracts_roundtrip() {
    let query = SearchQuery {
        text: "architecture".to_string(),
        filter: Some(SearchFilter {
            project_ids: Some(vec!["*".to_string()]),
            tags: Some(vec!["rust".to_string()]),
            status: Some("draft".to_string()),
            custom_property: Some(CustomPropertyFilter {
                key: "publish".to_string(),
                value: "false".to_string(),
            }),
            updated_after: None,
            updated_before: None,
        }),
        limit: Some(50),
    };
    let value = serde_json::to_value(&query).unwrap();
    assert_eq!(value["filter"]["projectIds"][0], "*");
    assert_eq!(value["filter"]["customProperty"]["key"], "publish");

    let hit = SearchHit {
        project_id: "p".to_string(),
        project_name: "P".to_string(),
        path: "Notes/A.md".to_string(),
        title: "A".to_string(),
        excerpt: "...".to_string(),
        tags: vec![],
        status: None,
        score: 1.0,
        matched_in: vec![MatchedField::Title, MatchedField::Content],
    };
    let value = serde_json::to_value(&hit).unwrap();
    assert_eq!(value["matchedIn"][0], "title");
    assert_eq!(value["matchedIn"][1], "content");

    assert_eq!(
        serde_json::to_string(&SyncAction::PullUpsert).unwrap(),
        "\"pull_upsert\""
    );
    assert_eq!(
        serde_json::to_string(&SyncConflictKind::BothModified).unwrap(),
        "\"both_modified\""
    );

    let manifest = SyncManifest {
        server_rev: 3,
        files: vec![FileManifestEntry {
            path: "Notes/A.md".to_string(),
            sha256: "abc".to_string(),
            size_bytes: 10,
            rev: 3,
            updated_at: None,
        }],
    };
    let value = serde_json::to_value(&manifest).unwrap();
    assert_eq!(value["serverRev"], 3);
    assert_eq!(value["files"][0]["sizeBytes"], 10);
}

#[test]
fn app_settings_read_zoom_saved_by_older_versions() {
    let settings: papyrion_core::AppSettings = serde_json::from_str(r#"{"noteZoom":1.5}"#).unwrap();
    assert_eq!(settings.ui_zoom, 1.5);
}

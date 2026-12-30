use indexmap::IndexMap;
use papyrion_core::{DomainError, FrontmatterPatch, FrontmatterValue};
use papyrion_markdown::{
    extract_headings, extract_plain_text, parse_document_metadata, patch_frontmatter,
    split_frontmatter,
};

fn string_value(value: &str) -> FrontmatterValue {
    FrontmatterValue::String(value.to_string())
}

#[test]
fn preserves_unknown_nested_yaml_types_and_order_when_editing_standard_fields() {
    let raw = r#"---
id: 0194b8c0-7a12-7c41-9f31-8a1e5d3a0001
title: Old Title
custom_score: 42
author:
  name: Ada
  orcid: "0000-0001"
publish: false
ratio: 1.75
created: 2026-12-18
tags:
  - alpha
extra_list:
  - a
  - b
status: draft
last_key: tail
---
# Body

Some *text* with $x^2$ math.
---
after rule
"#;

    let original_split = split_frontmatter(raw);
    let expected_body = original_split.body;

    let patch = FrontmatterPatch::new()
        .set("title", string_value("New Title"))
        .set("status", string_value("review"))
        .set(
            "tags",
            FrontmatterValue::Array(vec![string_value("alpha"), string_value("rust")]),
        );

    let updated = patch_frontmatter(raw, &patch).expect("patch should succeed");

    // Body byte-for-byte unchanged (including trailing newline and `---` rule).
    let updated_split = split_frontmatter(&updated);
    assert_eq!(updated_split.body, expected_body);
    assert_eq!(updated_split.line_ending, "\n");

    // Exact key ordering preserved; updated keys stay in place, no key appended.
    let yaml = updated_split.yaml_block.expect("yaml block present");
    let positions: Vec<usize> = [
        "id:",
        "title:",
        "custom_score:",
        "author:",
        "publish:",
        "ratio:",
        "created:",
        "tags:",
        "extra_list:",
        "status:",
        "last_key:",
    ]
    .iter()
    .map(|key| {
        yaml.find(key)
            .unwrap_or_else(|| panic!("missing key {key} in:\n{yaml}"))
    })
    .collect();
    let mut sorted = positions.clone();
    sorted.sort_unstable();
    assert_eq!(positions, sorted);
    assert!(yaml.contains("title: New Title"));
    assert!(yaml.contains("status: review"));

    // Parsed metadata round-trips custom fields in original order with types.
    let (metadata, body) = parse_document_metadata(&updated);
    assert!(metadata.parse_error.is_none());
    assert_eq!(body, expected_body);
    assert_eq!(
        metadata.id.as_deref(),
        Some("0194b8c0-7a12-7c41-9f31-8a1e5d3a0001")
    );
    assert_eq!(metadata.title.as_deref(), Some("New Title"));
    assert_eq!(metadata.created.as_deref(), Some("2026-12-18"));
    assert_eq!(metadata.status.as_deref(), Some("review"));
    assert_eq!(metadata.tags, vec!["alpha".to_string(), "rust".to_string()]);

    let keys: Vec<&str> = metadata
        .custom_fields
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(
        keys,
        vec![
            "custom_score",
            "author",
            "publish",
            "ratio",
            "extra_list",
            "last_key"
        ]
    );

    let custom: IndexMap<&str, &FrontmatterValue> = metadata
        .custom_fields
        .iter()
        .map(|(k, v)| (k.as_str(), v))
        .collect();
    assert_eq!(
        custom.get("custom_score"),
        Some(&&FrontmatterValue::Integer(42))
    );
    assert_eq!(custom.get("publish"), Some(&&FrontmatterValue::Bool(false)));
    assert_eq!(custom.get("ratio"), Some(&&FrontmatterValue::Float(1.75)));
    assert_eq!(
        custom.get("extra_list"),
        Some(&&FrontmatterValue::Array(vec![
            string_value("a"),
            string_value("b")
        ]))
    );
    assert_eq!(custom.get("last_key"), Some(&&string_value("tail")));

    match custom.get("author") {
        Some(FrontmatterValue::Object(map)) => {
            assert_eq!(map.get("name"), Some(&string_value("Ada")));
            assert_eq!(map.get("orcid"), Some(&string_value("0000-0001")));
            let keys: Vec<&String> = map.keys().collect();
            assert_eq!(keys, vec!["name", "orcid"]);
        }
        other => panic!("expected author object, got {other:?}"),
    }
}

#[test]
fn appends_new_keys_and_removes_only_listed_keys() {
    let raw = "---\ntitle: Doc\nkeep: 1\ndrop_me: old\n---\n\nBody text\n";
    let patch = FrontmatterPatch::new()
        .set("new_key", FrontmatterValue::String("added".into()))
        .remove("drop_me");
    let updated = patch_frontmatter(raw, &patch).expect("patch ok");
    let split = split_frontmatter(&updated);
    let yaml = split.yaml_block.expect("yaml");
    assert!(yaml.contains("keep: 1"));
    assert!(!yaml.contains("drop_me"));
    let title_pos = yaml.find("title:").expect("title");
    let keep_pos = yaml.find("keep:").expect("keep");
    let new_pos = yaml.find("new_key:").expect("new key");
    assert!(title_pos < keep_pos && keep_pos < new_pos);
    assert_eq!(split.body, "\nBody text\n");
}

#[test]
fn preserves_crlf_line_endings_and_body_bytes() {
    let raw =
        "---\r\ntitle: Old\r\ntags: [a, b]\r\n---\r\n# Heading\r\n\r\nBody\r\n---\r\nmore\r\n";
    let patch = FrontmatterPatch::new().set("title", string_value("New"));
    let updated = patch_frontmatter(raw, &patch).expect("patch ok");
    let split = split_frontmatter(&updated);
    assert_eq!(split.line_ending, "\r\n");
    assert!(updated.starts_with("---\r\n"));
    let yaml = split.yaml_block.expect("yaml");
    assert!(yaml.contains("title: New"));
    assert!(!yaml.contains("\n---"));
    assert_eq!(split.body, "# Heading\r\n\r\nBody\r\n---\r\nmore\r\n");
    // No bare LF inside frontmatter block.
    let prefix_end = updated.len() - split.body.len();
    let prefix = &updated[..prefix_end];
    assert!(!prefix.replace("\r\n", "").contains('\n'));
}

#[test]
fn adds_frontmatter_cleanly_to_document_without_frontmatter() {
    let raw = "# Hello\n\nBody paragraph.\n";
    let patch = FrontmatterPatch::new().set("status", string_value("draft"));
    let updated = patch_frontmatter(raw, &patch).expect("patch ok");
    assert_eq!(
        updated,
        "---\nstatus: draft\n---\n\n# Hello\n\nBody paragraph.\n"
    );
    let (metadata, body) = parse_document_metadata(&updated);
    assert_eq!(metadata.status.as_deref(), Some("draft"));
    // The inserted frontmatter ends with a blank line before the original body.
    assert_eq!(body, "\n# Hello\n\nBody paragraph.\n");
}

#[test]
fn patches_tags_given_as_comma_string_into_yaml_sequence() {
    let raw = "# No frontmatter\n";
    let patch = FrontmatterPatch::new().set("tags", string_value("rust, tauri, docs"));
    let updated = patch_frontmatter(raw, &patch).expect("patch ok");
    let (metadata, _) = parse_document_metadata(&updated);
    assert_eq!(
        metadata.tags,
        vec!["rust".to_string(), "tauri".to_string(), "docs".to_string()]
    );
    let split = split_frontmatter(&updated);
    let yaml = split.yaml_block.expect("yaml");
    assert!(yaml.contains("tags:\n- rust\n- tauri\n- docs"));
}

#[test]
fn handles_malformed_yaml_gracefully_on_read_and_refuses_destructive_patch() {
    let raw = "---\ntitle: [unclosed\ncustom: {a: 1\n---\n# Unfixable body\n";
    let (metadata, body) = parse_document_metadata(raw);
    assert!(metadata.parse_error.is_some());
    assert_eq!(body, raw);
    assert_eq!(metadata.title, None);
    assert!(metadata.tags.is_empty());

    let patch = FrontmatterPatch::new().set("title", string_value("Overwrite"));
    let result = patch_frontmatter(raw, &patch);
    match result {
        Err(DomainError::InvalidFrontmatter(_)) => {}
        other => panic!("expected InvalidFrontmatter, got {other:?}"),
    }
}

#[test]
fn reads_tags_from_sequence_and_comma_separated_string() {
    let sequence = "---\ntags:\n  - one\n  - two\n---\nbody\n";
    let (meta, body) = parse_document_metadata(sequence);
    assert_eq!(meta.tags, vec!["one".to_string(), "two".to_string()]);
    assert_eq!(body, "body\n");

    let comma = "---\ntags: one, two,  three\n---\nbody\n";
    let (meta, body) = parse_document_metadata(comma);
    assert_eq!(
        meta.tags,
        vec!["one".to_string(), "two".to_string(), "three".to_string()]
    );
    assert_eq!(body, "body\n");

    let inline = "---\ntags: [x, y]\n---\n";
    let (meta, body) = parse_document_metadata(inline);
    assert_eq!(meta.tags, vec!["x".to_string(), "y".to_string()]);
    assert_eq!(body, "");
}

#[test]
fn does_not_confuse_mid_document_horizontal_rule_with_frontmatter() {
    let raw = "# Title\n\n---\n\nAfter rule\n";
    let split = split_frontmatter(raw);
    assert!(split.yaml_block.is_none());
    assert_eq!(split.body, raw);
    let (metadata, body) = parse_document_metadata(raw);
    assert!(metadata.parse_error.is_none());
    assert!(metadata.title.is_none());
    assert_eq!(body, raw);
}

#[test]
fn normalizes_bom_and_handles_closing_dots_delimiter() {
    let raw = "\u{feff}---\ntitle: Bom Doc\n...\nBody\n";
    let split = split_frontmatter(raw);
    assert_eq!(split.yaml_block, Some("title: Bom Doc\n"));
    assert_eq!(split.body, "Body\n");
    let (metadata, body) = parse_document_metadata(raw);
    assert_eq!(metadata.title.as_deref(), Some("Bom Doc"));
    assert_eq!(body, "Body\n");

    let patched = patch_frontmatter(
        raw,
        &FrontmatterPatch::new().set("status", string_value("draft")),
    )
    .expect("patch ok");
    assert!(patched.starts_with("---\ntitle: Bom Doc\nstatus: draft\n---\nBody\n"));
}

#[test]
fn parser_extracts_headings_and_plain_text_ignoring_frontmatter_and_code() {
    let raw = "---\ntitle: Ignored Heading\n---\n# Real Heading\n\n## Second *One*\n\nSome **bold** text and `inline_code`.\n\n```rust\nfn main() {}\n```\n\n## Second *One*\n";
    let headings = extract_headings(raw);
    assert_eq!(headings.len(), 3);
    assert_eq!(headings[0].level, 1);
    assert_eq!(headings[0].text, "Real Heading");
    assert_eq!(headings[0].line, 4);
    assert_eq!(headings[1].level, 2);
    assert_eq!(headings[1].text, "Second One");
    assert_eq!(headings[2].text, "Second One");

    let plain = extract_plain_text(raw);
    assert!(!plain.contains("Ignored Heading"));
    assert!(plain.contains("Real Heading"));
    assert!(plain.contains("Some bold text and inline_code."));
    assert!(plain.contains("fn main() {}"));
    assert!(!plain.contains("```"));
    assert!(!plain.contains("**"));
}

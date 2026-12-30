use papyrion_markdown::{
    convert_wikilinks_to_relative_links, extract_and_resolve_links, extract_links,
    rewrite_links_on_move, CatalogEntry, LinkCatalog,
};

fn sample_catalog() -> LinkCatalog {
    LinkCatalog::new(vec![
        CatalogEntry {
            path: "Notes/Arch.md".into(),
            doc_id: Some("0194b8c0-7a12-7c41-9f31-8a1e5d3a0001".into()),
            title: Some("Architecture".into()),
        },
        CatalogEntry {
            path: "Notes/Other.md".into(),
            doc_id: None,
            title: Some("Other Note".into()),
        },
        CatalogEntry {
            path: "Notes/Sub/Deep.md".into(),
            doc_id: Some("0194b8c0-7a12-7c41-9f31-8a1e5d3a0002".into()),
            title: None,
        },
        CatalogEntry {
            path: "Boards/SystemDesign.excalidraw".into(),
            doc_id: None,
            title: Some("System Design".into()),
        },
        CatalogEntry {
            path: "Assets/Images/fig1.png".into(),
            doc_id: None,
            title: None,
        },
    ])
}

#[test]
fn extracts_all_link_forms_and_skips_code() {
    let raw = "\
---
title: Links
---
# Links

[[Arch]] and [[Notes/Arch|Custom Alias]] and [[Arch#Overview|Alias]].
[[id:0194b8c0-7a12-7c41-9f31-8a1e5d3a0001|By ID]]
![[Boards/SystemDesign.excalidraw]]
[Rel](./Other.md) and [Deep](Sub/Deep.md) and ![Figure](../Assets/Images/fig1.png)

`[[InlineCode]]` and `[code](./Other.md)` and ``[[DoubleCode]]``

```md
[[Fenced]] [fenced](./Other.md) ![[FencedEmbed]]
```

Missing [[DoesNotExist]] and [Broken](./Missing.md)
";

    let links = extract_links(raw);
    let targets: Vec<&str> = links.iter().map(|l| l.target.as_str()).collect();
    assert!(targets.contains(&"Arch"));
    assert!(targets.contains(&"Notes/Arch"));
    assert!(targets.contains(&"Notes/Arch"));
    assert!(targets.contains(&"id:0194b8c0-7a12-7c41-9f31-8a1e5d3a0001"));
    assert!(targets.contains(&"Boards/SystemDesign.excalidraw"));
    assert!(targets.contains(&"./Other.md"));
    assert!(targets.contains(&"Sub/Deep.md"));
    assert!(targets.contains(&"../Assets/Images/fig1.png"));
    assert!(targets.contains(&"DoesNotExist"));
    assert!(targets.contains(&"./Missing.md"));

    assert!(!targets.iter().any(|t| t.contains("InlineCode")));
    assert!(!targets.iter().any(|t| t.contains("DoubleCode")));
    assert!(!targets.iter().any(|t| t.contains("Fenced")));

    let fenced_occurrences = links
        .iter()
        .filter(|l| l.line >= 19 && l.line <= 21)
        .count();
    assert_eq!(fenced_occurrences, 0);

    // Aliased + heading wikilink.
    let arch_alias = links
        .iter()
        .find(|l| l.alias.as_deref() == Some("Custom Alias"))
        .expect("aliased wikilink");
    assert!(arch_alias.is_wikilink);
    assert!(!arch_alias.is_embed);
    assert_eq!(arch_alias.target, "Notes/Arch");
    assert_eq!(arch_alias.line, 6);
    assert_eq!(
        arch_alias.excerpt,
        "[[Arch]] and [[Notes/Arch|Custom Alias]] and [[Arch#Overview|Alias]]."
    );

    let heading_link = links
        .iter()
        .find(|l| l.heading.as_deref() == Some("Overview"))
        .expect("heading wikilink");
    assert_eq!(heading_link.target, "Arch");
    assert_eq!(heading_link.alias.as_deref(), Some("Alias"));

    let embed = links
        .iter()
        .find(|l| l.target == "Boards/SystemDesign.excalidraw")
        .expect("excalidraw embed");
    assert!(embed.is_embed);
    assert!(embed.is_wikilink);
    assert_eq!(embed.raw_text, "![[Boards/SystemDesign.excalidraw]]");

    let image = links
        .iter()
        .find(|l| l.target == "../Assets/Images/fig1.png")
        .expect("image link");
    assert!(image.is_embed);
    assert!(!image.is_wikilink);
    assert_eq!(image.raw_text, "![Figure](../Assets/Images/fig1.png)");

    // Excerpts are capped at 160 chars.
    assert!(links.iter().all(|l| l.excerpt.chars().count() <= 160));
}

#[test]
fn resolves_links_and_flags_broken_targets() {
    let catalog = sample_catalog();
    let raw = "\
[[Arch]]
[[Notes/Arch|Alias]]
[[Arch#Overview]]
[[id:0194b8c0-7a12-7c41-9f31-8a1e5d3a0001|By ID]]
![[Boards/SystemDesign.excalidraw]]
[Rel](./Other.md)
[Deep](Sub/Deep.md)
![Figure](../Assets/Images/fig1.png)
[[arch]]
[[DoesNotExist]]
[[id:0194b8c0-7a12-7c41-9f31-8a1e5d3a0002]]
";
    let resolved = extract_and_resolve_links(raw, "Notes/Test.md", &catalog);
    assert_eq!(resolved.len(), 11);
    assert_eq!(resolved[0].target_path.as_deref(), Some("Notes/Arch.md"));
    assert!(!resolved[0].is_broken);
    assert_eq!(resolved[1].target_path.as_deref(), Some("Notes/Arch.md"));
    assert_eq!(resolved[1].alias.as_deref(), Some("Alias"));
    assert_eq!(resolved[2].heading.as_deref(), Some("Overview"));
    assert_eq!(resolved[2].target_path.as_deref(), Some("Notes/Arch.md"));
    assert_eq!(resolved[3].target_path.as_deref(), Some("Notes/Arch.md"));
    assert_eq!(
        resolved[3].target_id.as_deref(),
        Some("0194b8c0-7a12-7c41-9f31-8a1e5d3a0001")
    );
    assert!(!resolved[3].is_broken);
    assert_eq!(
        resolved[4].target_path.as_deref(),
        Some("Boards/SystemDesign.excalidraw")
    );
    assert_eq!(resolved[5].target_path.as_deref(), Some("Notes/Other.md"));
    assert_eq!(
        resolved[6].target_path.as_deref(),
        Some("Notes/Sub/Deep.md")
    );
    assert_eq!(
        resolved[7].target_path.as_deref(),
        Some("Assets/Images/fig1.png")
    );
    assert_eq!(resolved[8].target_path.as_deref(), Some("Notes/Arch.md"));
    assert_eq!(resolved[9].target_path, None);
    assert!(resolved[9].is_broken);
    assert_eq!(
        resolved[10].target_path.as_deref(),
        Some("Notes/Sub/Deep.md")
    );
    assert_eq!(
        resolved[10].target_id.as_deref(),
        Some("0194b8c0-7a12-7c41-9f31-8a1e5d3a0002")
    );
    assert!(!resolved[10].is_broken);

    assert_eq!(
        catalog.title_for("Notes/Arch.md").as_deref(),
        Some("Architecture")
    );
    assert_eq!(
        catalog
            .resolve_by_id("0194b8c0-7a12-7c41-9f31-8a1e5d3a0002")
            .as_deref(),
        Some("Notes/Sub/Deep.md")
    );
    assert_eq!(catalog.resolve("Missing", "Notes/Test.md"), None);
}

#[test]
fn ambiguous_stem_is_not_resolved() {
    let catalog = LinkCatalog::new(vec![
        CatalogEntry {
            path: "A/Dup.md".into(),
            doc_id: None,
            title: None,
        },
        CatalogEntry {
            path: "B/Dup.md".into(),
            doc_id: None,
            title: None,
        },
    ]);
    assert_eq!(catalog.resolve("Dup", "Root.md"), None);
    assert_eq!(
        catalog.resolve("A/Dup", "Root.md").as_deref(),
        Some("A/Dup.md")
    );
}

#[test]
fn rewrites_wikilinks_and_relative_links_on_move_preserving_aliases_anchors_and_code() {
    let raw = "\
---
title: Sibling
---
See [[Old]], [[Notes/Old|Alias]], [[Old#Section|Alias]], [[id:OLDID|Keep]].
[old](./Old.md), [old no ext](./Old), [deep](Sub/Deep.md)
`[[Old]]` and `[old](./Old.md)`
```md
[[Old]] [old](./Old.md) ![[Old]]
```
";
    let (rewritten, changed) = rewrite_links_on_move(
        "Notes/Sibling.md",
        raw,
        "Notes/Old.md",
        "Research/New.md",
        Some("OLDID"),
    );
    assert!(changed);
    assert!(rewritten.contains("See [[Research/New]], [[Research/New|Alias]], [[Research/New#Section|Alias]], [[id:OLDID|Keep]]."));
    assert!(rewritten
        .contains("[old](../Research/New.md), [old no ext](../Research/New), [deep](Sub/Deep.md)"));
    assert!(rewritten.contains("`[[Old]]` and `[old](./Old.md)`"));
    assert!(rewritten.contains("```md\n[[Old]] [old](./Old.md) ![[Old]]\n```"));
    // Frontmatter untouched.
    assert!(rewritten.starts_with("---\ntitle: Sibling\n---\n"));

    // Re-running against the already-updated document produces no changes.
    let (again, changed_again) = rewrite_links_on_move(
        "Notes/Sibling.md",
        &rewritten,
        "Notes/Old.md",
        "Research/New.md",
        Some("OLDID"),
    );
    assert!(!changed_again);
    assert_eq!(again, rewritten);
}

#[test]
fn rewrites_references_in_nested_files_accurately() {
    let raw = "Ref [[Old]] and [[Old|Alias]] and [old](../Old.md) and [old2](../Old).\n";
    let (rewritten, changed) = rewrite_links_on_move(
        "Notes/Sub/Nested.md",
        raw,
        "Notes/Old.md",
        "Research/New.md",
        None,
    );
    assert!(changed);
    assert_eq!(
        rewritten,
        "Ref [[Research/New]] and [[Research/New|Alias]] and [old](../../Research/New.md) and [old2](../../Research/New).\n"
    );

    // Same-folder move keeps short relative form.
    let same_dir = "See [[Old]] and [old](./Old.md).\n";
    let (moved, changed) = rewrite_links_on_move(
        "Notes/Sibling.md",
        same_dir,
        "Notes/Old.md",
        "Notes/Renamed.md",
        None,
    );
    assert!(changed);
    assert!(moved.contains("[[Renamed]]"));
    assert!(moved.contains("[old](./Renamed.md)"));
}

#[test]
fn converts_wikilinks_to_relative_links_for_export() {
    let catalog = sample_catalog();
    let raw = "\
# Export

[[Arch]] and [[Arch|Custom Alias]] and [[Arch#Overview|Overview]] and [[id:0194b8c0-7a12-7c41-9f31-8a1e5d3a0001|By ID]]
![[Boards/SystemDesign.excalidraw]]
[[DoesNotExist]]

`[[Arch]]`
";
    let (converted, changed) = convert_wikilinks_to_relative_links(raw, "Notes/Test.md", &catalog);
    assert!(changed);
    assert!(converted.contains(
        "[Arch](./Arch.md) and [Custom Alias](./Arch.md) and [Overview](./Arch.md#Overview) and [By ID](./Arch.md)"
    ));
    assert!(converted.contains("![SystemDesign.excalidraw](../Boards/SystemDesign.excalidraw)"));
    assert!(converted.contains("[[DoesNotExist]]"));
    assert!(converted.contains("`[[Arch]]`"));

    let (_, changed_again) =
        convert_wikilinks_to_relative_links(&converted, "Notes/Test.md", &catalog);
    assert!(!changed_again);
}

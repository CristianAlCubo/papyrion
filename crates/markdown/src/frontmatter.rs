//! Lossless, order-preserving YAML frontmatter split, parse, and patch engine.
//!
//! Standard properties (`id`, `title`, `description`, `created`, `updated`,
//! `tags`, `status`) are exposed as typed fields on
//! [`papyrion_core::DocumentMetadata`], while every other key is preserved in
//! its original order and structure via `custom_fields`.

use indexmap::IndexMap;
use papyrion_core::{DocumentMetadata, DomainError, FrontmatterPatch, FrontmatterValue};
use serde_yaml::{Mapping, Number, Value};

/// Result of splitting a raw Markdown document into optional YAML frontmatter
/// and the remaining body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontmatterSplit<'a> {
    /// Raw YAML content between the opening and closing delimiters (without
    /// the delimiter lines themselves), or `None` when the document has no
    /// frontmatter.
    pub yaml_block: Option<&'a str>,
    /// Everything after the closing delimiter line (or the full document with
    /// an optional BOM stripped when there is no frontmatter).
    pub body: &'a str,
    /// Line ending used by the frontmatter block (`"\r\n"` or `"\n"`).
    pub line_ending: &'a str,
}

const UTF8_BOM: char = '\u{feff}';

fn strip_bom(raw: &str) -> &str {
    raw.strip_prefix(UTF8_BOM).unwrap_or(raw)
}

fn is_closing_delimiter(line_without_newline: &str) -> bool {
    let without_cr = line_without_newline
        .strip_suffix('\r')
        .unwrap_or(line_without_newline);
    let trimmed = without_cr.trim_end_matches([' ', '\t']);
    trimmed == "---" || trimmed == "..."
}

/// Splits a raw document into its optional YAML frontmatter block, body, and
/// detected line ending.
///
/// Frontmatter is only recognized when `---` appears at byte offset 0
/// (optionally after a UTF-8 BOM) followed by `\n` or `\r\n`, and a closing
/// `---` / `...` line exists. A horizontal rule later in the document is never
/// mistaken for frontmatter.
pub fn split_frontmatter(raw: &str) -> FrontmatterSplit<'_> {
    let stripped = strip_bom(raw);

    let (line_ending, rest) = if let Some(rest) = stripped.strip_prefix("---\r\n") {
        ("\r\n", rest)
    } else if let Some(rest) = stripped.strip_prefix("---\n") {
        ("\n", rest)
    } else {
        return FrontmatterSplit {
            yaml_block: None,
            body: stripped,
            line_ending: "\n",
        };
    };

    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let content = line.strip_suffix('\n').unwrap_or(line);
        if is_closing_delimiter(content) {
            let yaml_block = &rest[..line_start];
            let body = &rest[offset..];
            return FrontmatterSplit {
                yaml_block: Some(yaml_block),
                body,
                line_ending,
            };
        }
    }

    // Unclosed opening fence: treat the whole document as body (no frontmatter).
    FrontmatterSplit {
        yaml_block: None,
        body: stripped,
        line_ending: "\n",
    }
}

fn parse_yaml_mapping(yaml: &str) -> Result<Mapping, String> {
    let trimmed = yaml.trim();
    if trimmed.is_empty() {
        return Ok(Mapping::new());
    }
    let value: Value = serde_yaml::from_str(yaml).map_err(|e| e.to_string())?;
    match value {
        Value::Null => Ok(Mapping::new()),
        Value::Mapping(map) => Ok(map),
        _ => Err("frontmatter must be a YAML mapping".to_string()),
    }
}

fn yaml_to_frontmatter(value: &Value) -> FrontmatterValue {
    match value {
        Value::Null => FrontmatterValue::Null,
        Value::Bool(b) => FrontmatterValue::Bool(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                FrontmatterValue::Integer(i)
            } else if let Some(u) = n.as_u64() {
                match i64::try_from(u) {
                    Ok(i) => FrontmatterValue::Integer(i),
                    Err(_) => FrontmatterValue::Float(u as f64),
                }
            } else if let Some(f) = n.as_f64() {
                FrontmatterValue::Float(f)
            } else {
                FrontmatterValue::Null
            }
        }
        Value::String(s) => FrontmatterValue::String(s.clone()),
        Value::Sequence(seq) => {
            FrontmatterValue::Array(seq.iter().map(yaml_to_frontmatter).collect())
        }
        Value::Mapping(map) => {
            let mut out = IndexMap::new();
            for (k, v) in map {
                let key = yaml_key_to_string(k);
                out.insert(key, yaml_to_frontmatter(v));
            }
            FrontmatterValue::Object(out)
        }
        Value::Tagged(tagged) => yaml_to_frontmatter(&tagged.value),
    }
}

fn yaml_key_to_string(key: &Value) -> String {
    match key {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "null".to_string(),
        other => serde_yaml::to_string(other)
            .map(|s| s.trim().to_string())
            .unwrap_or_default(),
    }
}

fn frontmatter_to_yaml(value: &FrontmatterValue) -> Value {
    match value {
        FrontmatterValue::Null => Value::Null,
        FrontmatterValue::Bool(b) => Value::Bool(*b),
        FrontmatterValue::Integer(i) => Value::Number(Number::from(*i)),
        FrontmatterValue::Float(f) => Value::Number(Number::from(*f)),
        FrontmatterValue::String(s) => Value::String(s.clone()),
        FrontmatterValue::Array(items) => {
            Value::Sequence(items.iter().map(frontmatter_to_yaml).collect())
        }
        FrontmatterValue::Object(map) => {
            let mut out = Mapping::new();
            for (k, v) in map {
                out.insert(Value::String(k.clone()), frontmatter_to_yaml(v));
            }
            Value::Mapping(out)
        }
    }
}

fn scalar_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Tagged(tagged) => scalar_to_string(&tagged.value),
        _ => None,
    }
}

fn parse_tags(value: &Value) -> Vec<String> {
    match value {
        Value::Sequence(seq) => seq
            .iter()
            .filter_map(scalar_to_string)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Value::String(s) => s
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect(),
        other => scalar_to_string(other)
            .map(|s| vec![s.trim().to_string()])
            .unwrap_or_default(),
    }
}

fn normalize_tags_value(value: FrontmatterValue) -> FrontmatterValue {
    match value {
        FrontmatterValue::String(s) => FrontmatterValue::Array(
            s.split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .map(FrontmatterValue::String)
                .collect(),
        ),
        other => other,
    }
}

/// Parses a raw document's YAML frontmatter into typed metadata plus the
/// Markdown body without the frontmatter block.
///
/// Malformed YAML never fails document reading: the returned metadata carries
/// `parse_error` and the full raw document is returned as the body so the user
/// can repair it in Editing Mode.
pub fn parse_document_metadata(raw: &str) -> (DocumentMetadata, String) {
    let split = split_frontmatter(raw);
    let Some(yaml_block) = split.yaml_block else {
        return (DocumentMetadata::default(), split.body.to_string());
    };

    let mapping = match parse_yaml_mapping(yaml_block) {
        Ok(map) => map,
        Err(err) => {
            let metadata = DocumentMetadata {
                parse_error: Some(err),
                ..DocumentMetadata::default()
            };
            return (metadata, raw.to_string());
        }
    };

    let mut metadata = DocumentMetadata::default();
    for (key, value) in &mapping {
        let key = match key {
            Value::String(s) => s.as_str(),
            other => {
                let key_str = yaml_key_to_string(other);
                metadata
                    .custom_fields
                    .push((key_str, yaml_to_frontmatter(value)));
                continue;
            }
        };
        match key {
            "id" => metadata.id = scalar_to_string(value),
            "title" => metadata.title = scalar_to_string(value),
            "description" => metadata.description = scalar_to_string(value),
            "created" => metadata.created = scalar_to_string(value),
            "updated" => metadata.updated = scalar_to_string(value),
            "tags" => metadata.tags = parse_tags(value),
            "status" => metadata.status = scalar_to_string(value),
            other => metadata
                .custom_fields
                .push((other.to_string(), yaml_to_frontmatter(value))),
        }
    }

    (metadata, split.body.to_string())
}

fn serialize_mapping(mapping: &Mapping, line_ending: &str) -> Result<String, DomainError> {
    if mapping.is_empty() {
        return Ok(String::new());
    }
    let yaml = serde_yaml::to_string(&Value::Mapping(mapping.clone()))
        .map_err(|e| DomainError::InvalidFrontmatter(e.to_string()))?;
    if line_ending == "\n" {
        Ok(yaml)
    } else {
        Ok(yaml.replace('\n', line_ending))
    }
}

/// Applies a partial frontmatter patch while preserving all unmentioned keys,
/// their order, their nested structures/types, and the body byte-for-byte.
///
/// Refuses to modify malformed existing YAML frontmatter and returns
/// [`DomainError::InvalidFrontmatter`].
pub fn patch_frontmatter(raw: &str, patch: &FrontmatterPatch) -> Result<String, DomainError> {
    let split = split_frontmatter(raw);

    let mut mapping = match split.yaml_block {
        Some(yaml_block) => {
            parse_yaml_mapping(yaml_block).map_err(DomainError::InvalidFrontmatter)?
        }
        None => Mapping::new(),
    };

    for (key, value) in &patch.set {
        let normalized = if key == "tags" {
            normalize_tags_value(value.clone())
        } else {
            value.clone()
        };
        let yaml_value = frontmatter_to_yaml(&normalized);
        // `Mapping::insert` keeps the position of an existing key and appends
        // new keys at the end (IndexMap semantics).
        mapping.insert(Value::String(key.clone()), yaml_value);
    }

    for key in &patch.remove {
        mapping.remove(Value::String(key.clone()));
    }

    let had_frontmatter = split.yaml_block.is_some();
    let line_ending = if had_frontmatter {
        split.line_ending
    } else {
        "\n"
    };

    let yaml_body = serialize_mapping(&mapping, line_ending)?;
    let mut out = String::with_capacity(raw.len() + yaml_body.len() + 16);
    out.push_str("---");
    out.push_str(line_ending);
    out.push_str(&yaml_body);
    out.push_str("---");
    out.push_str(line_ending);
    if had_frontmatter {
        out.push_str(split.body);
    } else {
        out.push_str(line_ending);
        out.push_str(split.body);
    }
    Ok(out)
}

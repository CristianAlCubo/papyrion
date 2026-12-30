use std::fs;

use papyrion_core::{DomainError, ErrorCode, RelPath};

use crate::state::DesktopState;

/// A pure, testable HTTP-like response produced by the `papyrion-asset://`
/// URI scheme handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl AssetResponse {
    pub fn error(status: u16, message: &str) -> Self {
        Self {
            status,
            headers: vec![
                (
                    "Content-Type".to_string(),
                    "text/plain; charset=utf-8".to_string(),
                ),
                ("Access-Control-Allow-Origin".to_string(), "*".to_string()),
            ],
            body: message.as_bytes().to_vec(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    Full,
    Partial { start: u64, end: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeParseError {
    Malformed,
    Unsatisfiable,
}

/// Percent-decodes a URL path segment sequence (`%20`, UTF-8 bytes). `+` is
/// kept literal because it is valid inside file paths.
pub fn percent_decode(input: &str) -> Result<String, DomainError> {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' {
            if i + 2 >= bytes.len() {
                return Err(DomainError::Validation(
                    "malformed percent-encoding in asset URL".to_string(),
                ));
            }
            let hi = hex_value(bytes[i + 1]);
            let lo = hex_value(bytes[i + 2]);
            match (hi, lo) {
                (Some(hi), Some(lo)) => {
                    out.push((hi << 4) | lo);
                    i += 3;
                }
                _ => {
                    return Err(DomainError::Validation(
                        "malformed percent-encoding in asset URL".to_string(),
                    ));
                }
            }
        } else {
            out.push(b);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out)
        .map_err(|_| DomainError::Validation("asset URL is not valid UTF-8".to_string()))?;
    if decoded.contains('\0') {
        return Err(DomainError::Validation(
            "asset URL must not contain null bytes".to_string(),
        ));
    }
    Ok(decoded)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Parses an optional HTTP `Range` header into an absolute byte range for a
/// resource of `total_len` bytes.
///
/// Supports `bytes=START-END` and `bytes=START-`; clamps `END` to
/// `total_len - 1`. Returns `Malformed` for other syntax and `Unsatisfiable`
/// when the range lies outside the resource.
pub fn parse_range_header(
    header: Option<&str>,
    total_len: u64,
) -> Result<ByteRange, RangeParseError> {
    let Some(raw) = header else {
        return Ok(ByteRange::Full);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(ByteRange::Full);
    }
    let lower = trimmed.to_ascii_lowercase();
    let Some(spec) = lower.strip_prefix("bytes=") else {
        return Err(RangeParseError::Malformed);
    };
    let spec = spec.trim();
    if spec.is_empty() || spec.contains(',') {
        return Err(RangeParseError::Malformed);
    }
    let Some((start_raw, end_raw)) = spec.split_once('-') else {
        return Err(RangeParseError::Malformed);
    };
    let start_raw = start_raw.trim();
    if start_raw.is_empty() {
        // Suffix ranges (`bytes=-500`) are not part of the contract.
        return Err(RangeParseError::Malformed);
    }
    let start = start_raw
        .parse::<u64>()
        .map_err(|_| RangeParseError::Malformed)?;
    if total_len == 0 || start >= total_len {
        return Err(RangeParseError::Unsatisfiable);
    }
    let end = if end_raw.trim().is_empty() {
        total_len - 1
    } else {
        let parsed = end_raw
            .trim()
            .parse::<u64>()
            .map_err(|_| RangeParseError::Malformed)?;
        if start > parsed {
            return Err(RangeParseError::Unsatisfiable);
        }
        parsed.min(total_len - 1)
    };
    Ok(ByteRange::Partial { start, end })
}

/// Splits `/<projectId>/<encodedRelPath>` into its components.
pub fn parse_asset_url_path(path: &str) -> Result<(String, String), DomainError> {
    let trimmed = path.trim_start_matches('/');
    let Some((project_id, encoded_rel)) = trimmed.split_once('/') else {
        return Err(DomainError::Validation(
            "asset URL must be /<projectId>/<path>".to_string(),
        ));
    };
    if project_id.is_empty() || encoded_rel.is_empty() {
        return Err(DomainError::Validation(
            "asset URL must include a project id and path".to_string(),
        ));
    }
    let decoded = percent_decode(encoded_rel)?;
    Ok((project_id.to_string(), decoded))
}

fn status_for_domain_error(err: &DomainError) -> u16 {
    match err {
        DomainError::PathOutsideProject(_) => 403,
        DomainError::Validation(_) => 403,
        DomainError::NotFound(_) => 404,
        _ => match err.code() {
            ErrorCode::PathOutsideProject | ErrorCode::Forbidden => 403,
            ErrorCode::ValidationError => 403,
            ErrorCode::NotFound => 404,
            _ => 500,
        },
    }
}

/// Handles one `papyrion-asset://localhost/<projectId>/<encodedRelPath>`
/// request against the project root with strict confinement and Range support.
pub fn resolve_asset_request(
    state: &DesktopState,
    url_path: &str,
    range_header: Option<&str>,
) -> AssetResponse {
    let (project_id, decoded_rel) = match parse_asset_url_path(url_path) {
        Ok(parts) => parts,
        Err(_) => return AssetResponse::error(403, "invalid asset path"),
    };

    let backend = match state.backend_for(&project_id) {
        Ok(backend) => backend,
        Err(DomainError::NotFound(_)) => return AssetResponse::error(404, "project not found"),
        Err(err) => {
            return AssetResponse::error(status_for_domain_error(&err), "project unavailable")
        }
    };

    let rel = match backend.validate_public_path(&decoded_rel) {
        Ok(rel) => rel,
        Err(err) => {
            return AssetResponse::error(status_for_domain_error(&err), "forbidden asset path")
        }
    };

    match backend.resolve_safe_path(&rel) {
        Ok(_) => {}
        Err(err) => {
            return AssetResponse::error(status_for_domain_error(&err), "forbidden asset path")
        }
    }

    let full = match backend.resolve_safe_path(&rel) {
        Ok(path) => path,
        Err(err) => return AssetResponse::error(status_for_domain_error(&err), "forbidden"),
    };
    if !full.is_file() {
        return AssetResponse::error(404, "asset not found");
    }

    let data = match fs::read(&full) {
        Ok(bytes) => bytes,
        Err(_) => return AssetResponse::error(404, "asset unreadable"),
    };
    let total = data.len() as u64;
    let mime = mime_guess::from_path(&full)
        .first_or_octet_stream()
        .to_string();

    let range = match parse_range_header(range_header, total) {
        Ok(range) => range,
        Err(_) => {
            let mut resp = AssetResponse::error(416, "range not satisfiable");
            resp.headers
                .push(("Content-Range".to_string(), format!("bytes */{total}")));
            resp.headers
                .push(("Accept-Ranges".to_string(), "bytes".to_string()));
            return resp;
        }
    };

    match range {
        ByteRange::Full => AssetResponse {
            status: 200,
            headers: vec![
                ("Content-Type".to_string(), mime),
                ("Accept-Ranges".to_string(), "bytes".to_string()),
                ("Content-Length".to_string(), total.to_string()),
                ("Access-Control-Allow-Origin".to_string(), "*".to_string()),
            ],
            body: data,
        },
        ByteRange::Partial { start, end } => {
            let start_idx = usize::try_from(start).unwrap_or(0);
            let end_idx = usize::try_from(end.saturating_add(1)).unwrap_or(data.len());
            let slice = data
                .get(start_idx..end_idx.min(data.len()))
                .map(|s| s.to_vec())
                .unwrap_or_default();
            let len = slice.len();
            AssetResponse {
                status: 206,
                headers: vec![
                    ("Content-Type".to_string(), mime),
                    ("Accept-Ranges".to_string(), "bytes".to_string()),
                    (
                        "Content-Range".to_string(),
                        format!("bytes {start}-{end}/{total}"),
                    ),
                    ("Content-Length".to_string(), len.to_string()),
                    ("Access-Control-Allow-Origin".to_string(), "*".to_string()),
                ],
                body: slice,
            }
        }
    }
}

/// Parses a validated public relative path from a raw asset URL segment.
pub fn parse_confined_rel_path(raw: &str) -> Result<RelPath, DomainError> {
    let decoded = percent_decode(raw)?;
    let rel = RelPath::parse(&decoded)?;
    if rel.is_internal_papyrion() {
        return Err(DomainError::PathOutsideProject(
            "path inside .papyrion is not allowed".to_string(),
        ));
    }
    Ok(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn percent_decoding_handles_spaces_and_unicode() {
        assert_eq!(
            percent_decode("Assets/Images/My%20Pic%20%E2%9C%93.png").expect("decode"),
            "Assets/Images/My Pic ✓.png"
        );
        assert_eq!(percent_decode("a+b.png").expect("plus literal"), "a+b.png");
        assert!(percent_decode("bad%2").is_err());
        assert!(percent_decode("bad%ZZ").is_err());
        assert!(percent_decode("bad%00name").is_err());
    }

    #[test]
    fn range_parser_handles_valid_open_ended_clamped_and_invalid() {
        assert_eq!(parse_range_header(None, 100), Ok(ByteRange::Full));
        assert_eq!(
            parse_range_header(Some("bytes=0-9"), 100),
            Ok(ByteRange::Partial { start: 0, end: 9 })
        );
        // Open-ended range.
        assert_eq!(
            parse_range_header(Some("bytes=50-"), 100),
            Ok(ByteRange::Partial { start: 50, end: 99 })
        );
        // End clamped to file_len - 1.
        assert_eq!(
            parse_range_header(Some("bytes=10-500"), 100),
            Ok(ByteRange::Partial { start: 10, end: 99 })
        );
        // Exact final byte.
        assert_eq!(
            parse_range_header(Some("bytes=99-99"), 100),
            Ok(ByteRange::Partial { start: 99, end: 99 })
        );
        // Start at/after end of file -> unsatisfiable.
        assert_eq!(
            parse_range_header(Some("bytes=100-120"), 100),
            Err(RangeParseError::Unsatisfiable)
        );
        assert_eq!(
            parse_range_header(Some("bytes=200-"), 100),
            Err(RangeParseError::Unsatisfiable)
        );
        // start > end -> unsatisfiable.
        assert_eq!(
            parse_range_header(Some("bytes=20-10"), 100),
            Err(RangeParseError::Unsatisfiable)
        );
        // Malformed syntax -> 416.
        assert_eq!(
            parse_range_header(Some("items=0-10"), 100),
            Err(RangeParseError::Malformed)
        );
        assert_eq!(
            parse_range_header(Some("bytes=abc-def"), 100),
            Err(RangeParseError::Malformed)
        );
        assert_eq!(
            parse_range_header(Some("bytes=-50"), 100),
            Err(RangeParseError::Malformed)
        );
        assert_eq!(
            parse_range_header(Some("bytes=0-10, 20-30"), 100),
            Err(RangeParseError::Malformed)
        );
        // Empty resource.
        assert_eq!(
            parse_range_header(Some("bytes=0-0"), 0),
            Err(RangeParseError::Unsatisfiable)
        );
    }

    #[test]
    fn url_parser_rejects_path_traversal_in_raw_path() {
        assert!(parse_confined_rel_path("../secret.txt").is_err());
        assert!(parse_confined_rel_path("Notes/../../secret.txt").is_err());
        assert!(parse_confined_rel_path(".papyrion/config.json").is_err());
        assert!(parse_confined_rel_path("/absolute/path").is_err());
        let ok = parse_confined_rel_path("Assets%2FImages%2Fpic.png").expect("ok");
        assert_eq!(ok.as_str(), "Assets/Images/pic.png");
        let (pid, rel) = parse_asset_url_path("/p1/Assets/Images/a%20b.png").expect("parse");
        assert_eq!(pid, "p1");
        assert_eq!(rel, "Assets/Images/a b.png");
        assert!(parse_asset_url_path("/only-project").is_err());
    }

    #[test]
    fn protocol_serves_assets_with_range_and_confines_paths() {
        let tmp = TempDir::new().expect("temp dir");
        let state = DesktopState::new(&tmp.path().join("config")).expect("state");
        let root = tmp.path().join("Project");
        let summary = state
            .create_local_project("P", root.to_str().expect("utf8"))
            .expect("create project");
        let asset_dir = root.join("Assets/Images");
        fs::create_dir_all(&asset_dir).expect("mkdir");
        let file = asset_dir.join("My Pic.png");
        fs::write(&file, b"0123456789").expect("write asset");
        // A secret outside the project root must never be reachable.
        fs::write(tmp.path().join("secret.txt"), b"top secret").expect("secret");

        let full = resolve_asset_request(
            &state,
            &format!("/{}/Assets/Images/My%20Pic.png", summary.id),
            None,
        );
        assert_eq!(full.status, 200);
        assert_eq!(full.body, b"0123456789");
        assert!(full
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v == "image/png"));
        assert!(full
            .headers
            .iter()
            .any(|(k, v)| k == "Accept-Ranges" && v == "bytes"));

        let partial = resolve_asset_request(
            &state,
            &format!("/{}/Assets/Images/My%20Pic.png", summary.id),
            Some("bytes=2-5"),
        );
        assert_eq!(partial.status, 206);
        assert_eq!(partial.body, b"2345");
        assert!(partial
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Range" && v == "bytes 2-5/10"));
        assert!(partial
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Length" && v == "4"));

        let open_ended = resolve_asset_request(
            &state,
            &format!("/{}/Assets/Images/My%20Pic.png", summary.id),
            Some("bytes=7-"),
        );
        assert_eq!(open_ended.status, 206);
        assert_eq!(open_ended.body, b"789");

        let unsatisfiable = resolve_asset_request(
            &state,
            &format!("/{}/Assets/Images/My%20Pic.png", summary.id),
            Some("bytes=50-60"),
        );
        assert_eq!(unsatisfiable.status, 416);
        assert!(unsatisfiable
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Range" && v == "bytes */10"));

        // Traversal escape -> 403.
        let escape = resolve_asset_request(
            &state,
            &format!("/{}/%2e%2e/%2e%2e/secret.txt", summary.id),
            None,
        );
        assert_eq!(escape.status, 403);
        assert_eq!(escape.body, b"forbidden asset path");

        // Internal `.papyrion` access -> 403.
        let internal = resolve_asset_request(
            &state,
            &format!("/{}/.papyrion/config.json", summary.id),
            None,
        );
        assert_eq!(internal.status, 403);

        // Missing asset -> 404.
        let missing = resolve_asset_request(
            &state,
            &format!("/{}/Assets/Images/nope.png", summary.id),
            None,
        );
        assert_eq!(missing.status, 404);

        // Unknown project -> 404.
        let unknown =
            resolve_asset_request(&state, "/does-not-exist/Assets/Images/My%20Pic.png", None);
        assert_eq!(unknown.status, 404);
    }
}

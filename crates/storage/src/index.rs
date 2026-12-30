use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use chrono::{DateTime, Utc};
use papyrion_core::{
    BacklinkEntry, BrokenLinkEntry, DocumentMetadata, DomainError, InternalLinkRef, MatchedField,
    RelPath, SearchHit, SearchQuery,
};
use papyrion_markdown::{extract_and_resolve_links, extract_plain_text, parse_document_metadata};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const SCHEMA_VERSION: &str = "1";

const SCHEMA_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS documents (
    path TEXT PRIMARY KEY,
    doc_id TEXT,
    title TEXT NOT NULL,
    description TEXT,
    status TEXT,
    created_date TEXT,
    updated_date TEXT,
    sha256 TEXT NOT NULL,
    mtime_epoch INTEGER NOT NULL,
    size_bytes INTEGER NOT NULL,
    frontmatter_json TEXT NOT NULL,
    body_text TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_documents_doc_id ON documents(doc_id);
CREATE INDEX IF NOT EXISTS idx_documents_status ON documents(status);

CREATE TABLE IF NOT EXISTS document_tags (
    doc_path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (doc_path, tag)
);
CREATE INDEX IF NOT EXISTS idx_document_tags_tag ON document_tags(tag);

CREATE TABLE IF NOT EXISTS document_properties (
    doc_path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
    prop_key TEXT NOT NULL,
    prop_value TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_doc_props_kv ON document_properties(prop_key, prop_value);

CREATE TABLE IF NOT EXISTS document_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
    raw_text TEXT NOT NULL,
    target_path TEXT,
    target_id TEXT,
    heading TEXT,
    alias TEXT,
    line_number INTEGER NOT NULL,
    is_embed INTEGER NOT NULL DEFAULT 0,
    is_broken INTEGER NOT NULL DEFAULT 0,
    excerpt TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_links_source ON document_links(source_path);
CREATE INDEX IF NOT EXISTS idx_links_target ON document_links(target_path);
CREATE INDEX IF NOT EXISTS idx_links_broken ON document_links(is_broken);

CREATE VIRTUAL TABLE IF NOT EXISTS documents_fts USING fts5(
    path,
    title,
    tags,
    body_text,
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteCompletion {
    pub path: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataFacets {
    pub tags: Vec<String>,
    pub statuses: Vec<String>,
    pub custom_keys: Vec<String>,
}

/// Disposable SQLite FTS5 + metadata + link index (`docs/CONTRACTS.md §4`).
pub struct ProjectIndex {
    conn: Mutex<Connection>,
    root: PathBuf,
    project_id: String,
}

impl ProjectIndex {
    /// Opens (and creates schema if needed) the index database.
    pub fn open(project_root: &Path, project_id: &str) -> Result<Self, DomainError> {
        let db_path = project_root
            .join(".papyrion")
            .join("cache")
            .join("index.sqlite");
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        let conn = Connection::open(&db_path)
            .map_err(|e| DomainError::Internal(format!("open index sqlite: {e}")))?;
        Self::init_connection(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            root: project_root.to_path_buf(),
            project_id: project_id.to_string(),
        })
    }

    fn init_connection(conn: &Connection) -> Result<(), DomainError> {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
            .map_err(|e| DomainError::Internal(format!("sqlite pragma: {e}")))?;
        conn.execute_batch(SCHEMA_DDL)
            .map_err(|e| DomainError::Internal(format!("sqlite schema: {e}")))?;
        let version: Option<String> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| DomainError::Internal(format!("sqlite meta: {e}")))?;
        if version.as_deref() != Some(SCHEMA_VERSION) {
            conn.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?1)",
                params![SCHEMA_VERSION],
            )
            .map_err(|e| DomainError::Internal(format!("sqlite meta write: {e}")))?;
        }
        Ok(())
    }

    fn is_initialized(&self, project_id: &str) -> bool {
        let conn = match self.conn.lock() {
            Ok(c) => c,
            Err(_) => return false,
        };
        let stored: Result<Option<String>, _> = conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'indexed_project_id'",
                [],
                |row| row.get(0),
            )
            .optional();
        matches!(stored, Ok(Some(v)) if v == project_id)
    }

    fn mark_initialized(&self) -> Result<(), DomainError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('indexed_project_id', ?1)",
            params![self.project_id],
        )
        .map_err(|e| DomainError::Internal(format!("sqlite meta write: {e}")))?;
        Ok(())
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, DomainError> {
        self.conn
            .lock()
            .map_err(|_| DomainError::Internal("index mutex poisoned".to_string()))
    }

    /// Called on project open: rebuilds if index file is fresh/mismatched, else
    /// incrementally syncs changed files from disk.
    pub fn ensure_fresh(&self) -> Result<(), DomainError> {
        if !self.is_initialized(&self.project_id) {
            self.rebuild_all()?;
        } else {
            self.sync_changed_from_disk()?;
        }
        self.mark_initialized()
    }

    /// Rebuilds the entire index from `.md` files on disk.
    pub fn rebuild_all(&self) -> Result<(), DomainError> {
        let files = self.scan_markdown_files();
        {
            let conn = self.lock()?;
            conn.execute_batch(
                "DELETE FROM document_links; DELETE FROM document_properties; DELETE FROM document_tags; DELETE FROM documents_fts; DELETE FROM documents;",
            )
            .map_err(|e| DomainError::Internal(format!("clear index: {e}")))?;
            for file in &files {
                if let Ok((raw, sha, mtime, size)) = read_doc_file(&file.path) {
                    if let Err(e) =
                        write_document_row(&conn, file.rel.as_str(), &raw, &sha, mtime, size)
                    {
                        tracing::warn!(error = %e, path = %file.rel, "failed indexing document");
                    }
                }
            }
        }
        self.rebuild_links_all()?;
        self.mark_initialized()?;
        Ok(())
    }

    fn scan_markdown_files(&self) -> Vec<MarkdownFile> {
        let mut out = Vec::new();
        for entry in walkdir::WalkDir::new(&self.root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir()
                    && (name == ".papyrion" || name == ".git" || name == "node_modules"))
            })
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path().to_path_buf();
            if !path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
                .unwrap_or(false)
            {
                continue;
            }
            if let Ok(rel_raw) = path.strip_prefix(&self.root) {
                let rel_str = rel_raw.to_string_lossy().replace('\\', "/");
                if let Ok(rel) = RelPath::parse(&rel_str) {
                    if !rel.is_internal_papyrion() {
                        out.push(MarkdownFile { rel, path });
                    }
                }
            }
        }
        out
    }

    fn sync_changed_from_disk(&self) -> Result<(), DomainError> {
        let files = self.scan_markdown_files();
        let mut existing: HashMap<String, (i64, i64)> = HashMap::new();
        {
            let conn = self.lock()?;
            let mut stmt = conn
                .prepare("SELECT path, mtime_epoch, size_bytes FROM documents")
                .map_err(|e| DomainError::Internal(format!("sqlite prepare: {e}")))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| DomainError::Internal(format!("sqlite query: {e}")))?;
            for row in rows.flatten() {
                existing.insert(row.0, (row.1, row.2));
            }
        }

        let mut seen = HashSet::new();
        let mut changed = false;
        let mut to_write: Vec<(String, String, String, i64, i64)> = Vec::new();
        for file in &files {
            let rel_str = file.rel.as_str().to_string();
            seen.insert(rel_str.clone());
            let Ok(meta) = fs::metadata(&file.path) else {
                continue;
            };
            let mtime = mtime_epoch(&meta);
            let size = meta.len() as i64;
            let unchanged = existing
                .get(&rel_str)
                .map(|(m, s)| *m == mtime && *s == size)
                .unwrap_or(false);
            if unchanged {
                continue;
            }
            let Ok(bytes) = fs::read(&file.path) else {
                continue;
            };
            let sha = crate::atomic::sha256_bytes(&bytes);
            let raw = String::from_utf8_lossy(&bytes).to_string();
            to_write.push((rel_str, raw, sha, mtime, size));
            changed = true;
        }
        let removed: Vec<String> = existing
            .keys()
            .filter(|p| !seen.contains(*p))
            .cloned()
            .collect();
        if !removed.is_empty() {
            changed = true;
        }

        {
            let conn = self.lock()?;
            for path in &removed {
                conn.execute("DELETE FROM documents_fts WHERE path = ?1", params![path])
                    .map_err(|e| DomainError::Internal(format!("fts delete: {e}")))?;
                conn.execute("DELETE FROM documents WHERE path = ?1", params![path])
                    .map_err(|e| DomainError::Internal(format!("doc delete: {e}")))?;
            }
            for (path, raw, sha, mtime, size) in &to_write {
                if let Err(e) = write_document_row(&conn, path, raw, sha, *mtime, *size) {
                    tracing::warn!(error = %e, path = %path, "failed incremental indexing");
                }
            }
        }
        if changed {
            self.rebuild_links_all()?;
        }
        Ok(())
    }

    /// Rebuilds the `document_links` table from the current documents on disk.
    pub fn rebuild_links_all(&self) -> Result<(), DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT path FROM documents ORDER BY path")
            .map_err(|e| DomainError::Internal(format!("sqlite prepare: {e}")))?;
        let paths: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| DomainError::Internal(format!("sqlite query: {e}")))?
            .flatten()
            .collect();
        drop(stmt);

        // Build catalog from current rows.
        let catalog = build_catalog(&conn)?;
        conn.execute("DELETE FROM document_links", [])
            .map_err(|e| DomainError::Internal(format!("clear links: {e}")))?;
        for path in paths {
            let disk_path = self.root.join(&path);
            let Ok(raw) = fs::read_to_string(&disk_path) else {
                continue;
            };
            let (_meta, body) = parse_document_metadata(&raw);
            let links = extract_and_resolve_links(&body, &path, &catalog);
            insert_links(&conn, &path, &links)?;
        }
        Ok(())
    }

    /// Upserts a single document (metadata, tags, properties, FTS, links).
    pub fn upsert_document(
        &self,
        doc_path: &RelPath,
        raw_content: &str,
        sha256: &str,
        mtime_epoch: i64,
        size_bytes: i64,
    ) -> Result<(), DomainError> {
        let conn = self.lock()?;
        write_document_row(
            &conn,
            doc_path.as_str(),
            raw_content,
            sha256,
            mtime_epoch,
            size_bytes,
        )?;
        let catalog = build_catalog(&conn)?;
        let (_meta, body) = parse_document_metadata(raw_content);
        let links = extract_and_resolve_links(&body, doc_path.as_str(), &catalog);
        conn.execute(
            "DELETE FROM document_links WHERE source_path = ?1",
            params![doc_path.as_str()],
        )
        .map_err(|e| DomainError::Internal(format!("delete old links: {e}")))?;
        insert_links(&conn, doc_path.as_str(), &links)?;
        Ok(())
    }

    pub fn delete_document(&self, doc_path: &RelPath) -> Result<(), DomainError> {
        {
            let conn = self.lock()?;
            conn.execute(
                "DELETE FROM documents_fts WHERE path = ?1",
                params![doc_path.as_str()],
            )
            .map_err(|e| DomainError::Internal(format!("fts delete: {e}")))?;
            conn.execute(
                "DELETE FROM documents WHERE path = ?1",
                params![doc_path.as_str()],
            )
            .map_err(|e| DomainError::Internal(format!("doc delete: {e}")))?;
        }
        self.rebuild_links_all()
    }

    pub fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, DomainError> {
        let limit = query.limit.unwrap_or(50).clamp(1, 500) as i64;
        let conn = self.lock()?;
        let trimmed = query.text.trim();
        let tokens = tokenize_query(trimmed);

        let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();
        let mut sql;

        if !trimmed.is_empty() && !tokens.is_empty() {
            sql = String::from(
                "SELECT d.path, d.title, d.description, d.status, d.frontmatter_json, d.body_text, \
                 COALESCE((SELECT group_concat(tag, char(31)) FROM document_tags t WHERE t.doc_path = d.path), ''), \
                 -bm25(documents_fts) AS score \
                 FROM documents_fts JOIN documents d ON d.path = documents_fts.path \
                 WHERE documents_fts MATCH ?",
            );
            params_vec.push(rusqlite::types::Value::Text(fts_match_expression(&tokens)));
        } else if !trimmed.is_empty() {
            sql = String::from(
                "SELECT d.path, d.title, d.description, d.status, d.frontmatter_json, d.body_text, \
                 COALESCE((SELECT group_concat(tag, char(31)) FROM document_tags t WHERE t.doc_path = d.path), ''), \
                 1.0 AS score \
                 FROM documents d \
                 WHERE (lower(d.title) LIKE lower(?) OR lower(d.path) LIKE lower(?) OR lower(d.body_text) LIKE lower(?) OR lower(d.frontmatter_json) LIKE lower(?))",
            );
            let like = format!("%{trimmed}%");
            for _ in 0..4 {
                params_vec.push(rusqlite::types::Value::Text(like.clone()));
            }
        } else {
            sql = String::from(
                "SELECT d.path, d.title, d.description, d.status, d.frontmatter_json, d.body_text, \
                 COALESCE((SELECT group_concat(tag, char(31)) FROM document_tags t WHERE t.doc_path = d.path), ''), \
                 1.0 AS score \
                 FROM documents d WHERE 1=1",
            );
        }

        if let Some(filter) = &query.filter {
            if let Some(tags) = &filter.tags {
                for tag in tags {
                    sql.push_str(
                        " AND EXISTS (SELECT 1 FROM document_tags ft WHERE ft.doc_path = d.path AND lower(ft.tag) = lower(?))",
                    );
                    params_vec.push(rusqlite::types::Value::Text(tag.clone()));
                }
            }
            if let Some(status) = &filter.status {
                sql.push_str(" AND lower(COALESCE(d.status, '')) = lower(?)");
                params_vec.push(rusqlite::types::Value::Text(status.clone()));
            }
            if let Some(cp) = &filter.custom_property {
                sql.push_str(
                    " AND EXISTS (SELECT 1 FROM document_properties p WHERE p.doc_path = d.path AND lower(p.prop_key) = lower(?) AND lower(p.prop_value) = lower(?))",
                );
                params_vec.push(rusqlite::types::Value::Text(cp.key.clone()));
                params_vec.push(rusqlite::types::Value::Text(cp.value.clone()));
            }
            if let Some(after) = &filter.updated_after {
                sql.push_str(
                    " AND COALESCE(NULLIF(d.updated_date, ''), strftime('%Y-%m-%dT%H:%M:%SZ', d.mtime_epoch, 'unixepoch')) >= ?",
                );
                params_vec.push(rusqlite::types::Value::Text(after.clone()));
            }
            if let Some(before) = &filter.updated_before {
                sql.push_str(
                    " AND COALESCE(NULLIF(d.updated_date, ''), strftime('%Y-%m-%dT%H:%M:%SZ', d.mtime_epoch, 'unixepoch')) <= ?",
                );
                params_vec.push(rusqlite::types::Value::Text(before.clone()));
            }
        }

        if !trimmed.is_empty() && !tokens.is_empty() {
            sql.push_str(" ORDER BY bm25(documents_fts) ASC, d.path ASC LIMIT ?");
        } else {
            sql.push_str(" ORDER BY d.mtime_epoch DESC, d.path ASC LIMIT ?");
        }
        params_vec.push(rusqlite::types::Value::Integer(limit));

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| DomainError::Internal(format!("sqlite search prepare: {e}")))?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(params_vec.iter()), |row| {
                Ok(SearchRow {
                    path: row.get(0)?,
                    title: row.get(1)?,
                    _description: row.get(2)?,
                    status: row.get(3)?,
                    frontmatter_json: row.get(4)?,
                    body_text: row.get(5)?,
                    tags: row.get::<_, String>(6)?,
                    score: row.get::<_, f64>(7).unwrap_or(0.0),
                })
            })
            .map_err(|e| DomainError::Internal(format!("sqlite search query: {e}")))?;

        let mut hits = Vec::new();
        for row in rows.flatten() {
            let tags: Vec<String> = row
                .tags
                .split('\u{1f}')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
            let lower_query = trimmed.to_lowercase();
            let path_lower = row.path.to_lowercase();
            let file_name_lower = path_lower
                .rsplit('/')
                .next()
                .unwrap_or(&path_lower)
                .to_string();
            let title_lower = row.title.to_lowercase();
            let body_lower = row.body_text.to_lowercase();
            let meta_lower = row.frontmatter_json.to_lowercase();

            let mut matched_in: Vec<MatchedField> = Vec::new();
            if !trimmed.is_empty() {
                let matches_title = tokens
                    .iter()
                    .any(|t| title_lower.contains(&t.to_lowercase()));
                let matches_filename = tokens
                    .iter()
                    .any(|t| file_name_lower.contains(&t.to_lowercase()));
                let matches_content = tokens
                    .iter()
                    .any(|t| body_lower.contains(&t.to_lowercase()));
                let matches_meta = tokens.iter().any(|t| {
                    meta_lower.contains(&t.to_lowercase())
                        || tags
                            .iter()
                            .any(|tag| tag.to_lowercase().contains(&t.to_lowercase()))
                });
                if matches_title {
                    matched_in.push(MatchedField::Title);
                }
                if matches_filename {
                    matched_in.push(MatchedField::Filename);
                }
                if matches_content {
                    matched_in.push(MatchedField::Content);
                }
                if matches_meta {
                    matched_in.push(MatchedField::Metadata);
                }
            }

            let excerpt = make_excerpt(&row.body_text, &tokens, &lower_query);
            let mut score = row.score;
            if score < 0.0 {
                score = 0.0;
            }
            if score == 0.0 {
                score = 1.0;
            }
            if matched_in.contains(&MatchedField::Title) {
                score += 2.0;
            }
            hits.push(SearchHit {
                project_id: self.project_id.clone(),
                project_name: String::new(),
                path: row.path,
                title: row.title,
                excerpt,
                tags,
                status: row.status,
                score,
                matched_in,
            });
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.path.cmp(&b.path))
        });
        Ok(hits)
    }

    pub fn get_backlinks(&self, target: &RelPath) -> Result<Vec<BacklinkEntry>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT l.source_path, COALESCE(d.title, ''), l.line_number, l.excerpt \
                 FROM document_links l LEFT JOIN documents d ON d.path = l.source_path \
                 WHERE l.target_path = ?1 AND l.is_broken = 0 \
                 ORDER BY l.source_path, l.line_number",
            )
            .map_err(|e| DomainError::Internal(format!("backlinks prepare: {e}")))?;
        let rows = stmt
            .query_map(params![target.as_str()], |row| {
                Ok(BacklinkEntry {
                    source_path: row.get(0)?,
                    source_title: row.get(1)?,
                    line: row.get::<_, i64>(2)? as usize,
                    excerpt: row.get(3)?,
                })
            })
            .map_err(|e| DomainError::Internal(format!("backlinks query: {e}")))?;
        Ok(rows.flatten().collect())
    }

    pub fn list_broken_links(&self) -> Result<Vec<BrokenLinkEntry>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT l.source_path, COALESCE(d.title, ''), l.raw_text, l.line_number \
                 FROM document_links l LEFT JOIN documents d ON d.path = l.source_path \
                 WHERE l.is_broken = 1 \
                 ORDER BY l.source_path, l.line_number",
            )
            .map_err(|e| DomainError::Internal(format!("broken links prepare: {e}")))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(BrokenLinkEntry {
                    source_path: row.get(0)?,
                    source_title: row.get(1)?,
                    raw_text: row.get(2)?,
                    line: row.get::<_, i64>(3)? as usize,
                })
            })
            .map_err(|e| DomainError::Internal(format!("broken links query: {e}")))?;
        Ok(rows.flatten().collect())
    }

    pub fn get_outgoing_links(
        &self,
        source: &RelPath,
    ) -> Result<Vec<InternalLinkRef>, DomainError> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT raw_text, target_path, target_id, heading, alias, line_number, is_embed, is_broken \
                 FROM document_links WHERE source_path = ?1 ORDER BY line_number, id",
            )
            .map_err(|e| DomainError::Internal(format!("outgoing links prepare: {e}")))?;
        let rows = stmt
            .query_map(params![source.as_str()], |row| {
                Ok(InternalLinkRef {
                    raw_text: row.get(0)?,
                    target_path: row.get(1)?,
                    target_id: row.get(2)?,
                    heading: row.get(3)?,
                    alias: row.get(4)?,
                    line: row.get::<_, i64>(5)? as usize,
                    is_embed: row.get::<_, i64>(6)? != 0,
                    is_broken: row.get::<_, i64>(7)? != 0,
                })
            })
            .map_err(|e| DomainError::Internal(format!("outgoing links query: {e}")))?;
        Ok(rows.flatten().collect())
    }

    pub fn list_note_completions(&self, query: &str) -> Result<Vec<NoteCompletion>, DomainError> {
        let conn = self.lock()?;
        let like = format!("%{}%", query.trim());
        let mut stmt = conn
            .prepare(
                "SELECT path, title, doc_id FROM documents \
                 WHERE title LIKE ?1 COLLATE NOCASE OR path LIKE ?1 COLLATE NOCASE \
                 ORDER BY CASE WHEN lower(title) LIKE lower(?2) THEN 0 ELSE 1 END, title LIMIT 30",
            )
            .map_err(|e| DomainError::Internal(format!("completions prepare: {e}")))?;
        let prefix = format!("{}%", query.trim());
        let rows = stmt
            .query_map(params![like, prefix], |row| {
                Ok(NoteCompletion {
                    path: row.get(0)?,
                    title: row.get(1)?,
                    id: row.get(2)?,
                })
            })
            .map_err(|e| DomainError::Internal(format!("completions query: {e}")))?;
        Ok(rows.flatten().collect())
    }

    pub fn metadata_facets(&self) -> Result<MetadataFacets, DomainError> {
        let conn = self.lock()?;
        let collect = |sql: &str| -> Result<Vec<String>, DomainError> {
            let mut stmt = conn
                .prepare(sql)
                .map_err(|e| DomainError::Internal(format!("facets prepare: {e}")))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| DomainError::Internal(format!("facets query: {e}")))?;
            Ok(rows.flatten().collect())
        };
        Ok(MetadataFacets {
            tags: collect("SELECT DISTINCT tag FROM document_tags ORDER BY lower(tag)")?,
            statuses: collect(
                "SELECT DISTINCT status FROM documents WHERE status IS NOT NULL AND status != '' ORDER BY lower(status)",
            )?,
            custom_keys: collect(
                "SELECT DISTINCT prop_key FROM document_properties ORDER BY lower(prop_key)",
            )?,
        })
    }

    pub fn count_documents(&self) -> Result<usize, DomainError> {
        let conn = self.lock()?;
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |row| row.get(0))
            .map_err(|e| DomainError::Internal(format!("count documents: {e}")))?;
        Ok(count.max(0) as usize)
    }
}

struct MarkdownFile {
    rel: RelPath,
    path: PathBuf,
}

struct SearchRow {
    path: String,
    title: String,
    _description: Option<String>,
    status: Option<String>,
    frontmatter_json: String,
    body_text: String,
    tags: String,
    score: f64,
}

fn mtime_epoch(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn read_doc_file(path: &Path) -> Result<(String, String, i64, i64), DomainError> {
    let meta = fs::metadata(path).map_err(|e| DomainError::io("metadata", e))?;
    let bytes = fs::read(path).map_err(|e| DomainError::io("read", e))?;
    let sha = crate::atomic::sha256_bytes(&bytes);
    let raw = String::from_utf8_lossy(&bytes).to_string();
    Ok((raw, sha, mtime_epoch(&meta), meta.len() as i64))
}

fn title_for(doc_path: &str, metadata: &DocumentMetadata) -> String {
    if let Some(title) = metadata.title.as_deref() {
        if !title.trim().is_empty() {
            return title.trim().to_string();
        }
    }
    RelPath::parse(doc_path)
        .map(|p| p.stem().to_string())
        .unwrap_or_else(|_| doc_path.to_string())
}

fn write_document_row(
    conn: &Connection,
    doc_path: &str,
    raw_content: &str,
    sha256: &str,
    mtime_epoch: i64,
    size_bytes: i64,
) -> Result<(), DomainError> {
    let (metadata, body) = parse_document_metadata(raw_content);
    let title = title_for(doc_path, &metadata);
    let plain_body = extract_plain_text(&body);
    let tags_text = metadata.tags.join(" ");
    let frontmatter_json = serde_json::to_string(&metadata)
        .map_err(|e| DomainError::Internal(format!("serialize metadata: {e}")))?;

    conn.execute("DELETE FROM documents WHERE path = ?1", params![doc_path])
        .map_err(|e| DomainError::Internal(format!("delete doc row: {e}")))?;
    conn.execute(
        "DELETE FROM documents_fts WHERE path = ?1",
        params![doc_path],
    )
    .map_err(|e| DomainError::Internal(format!("delete fts row: {e}")))?;

    conn.execute(
        "INSERT INTO documents (path, doc_id, title, description, status, created_date, updated_date, sha256, mtime_epoch, size_bytes, frontmatter_json, body_text) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            doc_path,
            metadata.id,
            title,
            metadata.description,
            metadata.status,
            metadata.created,
            metadata.updated,
            sha256,
            mtime_epoch,
            size_bytes,
            frontmatter_json,
            plain_body
        ],
    )
    .map_err(|e| DomainError::Internal(format!("insert doc row: {e}")))?;

    conn.execute(
        "DELETE FROM document_tags WHERE doc_path = ?1",
        params![doc_path],
    )
    .map_err(|e| DomainError::Internal(format!("delete tags: {e}")))?;
    for tag in &metadata.tags {
        let normalized = tag.trim().trim_start_matches('#').to_string();
        if normalized.is_empty() {
            continue;
        }
        let _ = conn.execute(
            "INSERT OR IGNORE INTO document_tags (doc_path, tag) VALUES (?1, ?2)",
            params![doc_path, normalized],
        );
    }

    conn.execute(
        "DELETE FROM document_properties WHERE doc_path = ?1",
        params![doc_path],
    )
    .map_err(|e| DomainError::Internal(format!("delete props: {e}")))?;
    for (key, value) in &metadata.custom_fields {
        let _ = conn.execute(
            "INSERT INTO document_properties (doc_path, prop_key, prop_value) VALUES (?1, ?2, ?3)",
            params![doc_path, key, value.to_display_string()],
        );
    }

    conn.execute(
        "INSERT INTO documents_fts (path, title, tags, body_text) VALUES (?1, ?2, ?3, ?4)",
        params![doc_path, title, tags_text, plain_body],
    )
    .map_err(|e| DomainError::Internal(format!("insert fts row: {e}")))?;

    Ok(())
}

fn build_catalog(conn: &Connection) -> Result<papyrion_markdown::LinkCatalog, DomainError> {
    let mut stmt = conn
        .prepare("SELECT path, doc_id, title FROM documents ORDER BY path")
        .map_err(|e| DomainError::Internal(format!("catalog prepare: {e}")))?;
    let entries: Vec<papyrion_markdown::CatalogEntry> = stmt
        .query_map([], |row| {
            Ok(papyrion_markdown::CatalogEntry {
                path: row.get(0)?,
                doc_id: row.get(1)?,
                title: row.get(2)?,
            })
        })
        .map_err(|e| DomainError::Internal(format!("catalog query: {e}")))?
        .flatten()
        .collect();
    Ok(papyrion_markdown::LinkCatalog::new(entries))
}

fn insert_links(
    conn: &Connection,
    source_path: &str,
    links: &[papyrion_markdown::ResolvedLink],
) -> Result<(), DomainError> {
    for link in links {
        let _ = conn.execute(
            "INSERT INTO document_links (source_path, raw_text, target_path, target_id, heading, alias, line_number, is_embed, is_broken, excerpt) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                source_path,
                link.raw_text,
                link.target_path,
                link.target_id,
                link.heading,
                link.alias,
                link.line as i64,
                if link.is_embed { 1 } else { 0 },
                if link.is_broken { 1 } else { 0 },
                link.excerpt
            ],
        );
    }
    Ok(())
}

fn tokenize_query(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn fts_match_expression(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|tok| format!("\"{}\"*", tok.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn make_excerpt(body: &str, tokens: &[String], lower_query: &str) -> String {
    let collapsed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    let lower = collapsed.to_lowercase();
    let mut found: Option<usize> = None;
    if !lower_query.is_empty() {
        if let Some(pos) = lower.find(lower_query) {
            found = Some(pos);
        }
    }
    if found.is_none() {
        for token in tokens {
            if let Some(pos) = lower.find(&token.to_lowercase()) {
                found = Some(pos);
                break;
            }
        }
    }
    let chars: Vec<char> = collapsed.chars().collect();
    match found {
        Some(byte_pos) => {
            let char_pos = collapsed[..byte_pos].chars().count();
            let start = char_pos.saturating_sub(70);
            let end = (char_pos + 110).min(chars.len());
            let snippet: String = chars[start..end].iter().collect();
            let mut out = String::new();
            if start > 0 {
                out.push('…');
            }
            out.push_str(snippet.trim());
            if end < chars.len() {
                out.push('…');
            }
            out
        }
        None => {
            let end = chars.len().min(160);
            let mut out: String = chars[..end].iter().collect();
            if end < chars.len() {
                out.push('…');
            }
            out
        }
    }
}

/// Exposed for `LocalStorageBackend` when building hits with project name.
pub fn attach_project_meta(hits: &mut [SearchHit], project_id: &str, project_name: &str) {
    for hit in hits {
        hit.project_id = project_id.to_string();
        hit.project_name = project_name.to_string();
    }
}

/// Returns the current UTC time as a `DateTime<Utc>` (helper for callers).
pub fn utc_now() -> DateTime<Utc> {
    Utc::now()
}

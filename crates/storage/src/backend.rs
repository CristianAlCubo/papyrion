use std::path::Path;

use async_trait::async_trait;
use papyrion_core::{
    BacklinkEntry, BrokenLinkEntry, DocumentPayload, DomainError, FileNode, RelPath,
    SaveDocumentResult, SearchHit, SearchQuery,
};

/// Unified storage abstraction (`docs/ARCHITECTURE.md §3.1`).
///
/// Both local projects and remote-connected project working copies use this
/// trait. Remote projects are mirrored into a local working directory and
/// synchronized by `papyrion-sync`.
#[async_trait]
pub trait StorageBackend: Send + Sync {
    fn project_id(&self) -> &str;
    fn root_path(&self) -> &Path;

    async fn list_tree(&self) -> Result<Vec<FileNode>, DomainError>;
    async fn read_document(&self, path: &RelPath) -> Result<DocumentPayload, DomainError>;
    async fn write_document(
        &self,
        path: &RelPath,
        content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<SaveDocumentResult, DomainError>;
    async fn read_binary(&self, path: &RelPath) -> Result<Vec<u8>, DomainError>;
    async fn write_binary(
        &self,
        path: &RelPath,
        bytes: &[u8],
        expected_sha256: Option<&str>,
    ) -> Result<String, DomainError>;
    async fn create_folder(&self, path: &RelPath) -> Result<FileNode, DomainError>;
    async fn rename_or_move(
        &self,
        from: &RelPath,
        to: &RelPath,
        update_references: bool,
    ) -> Result<Vec<String>, DomainError>;
    async fn delete_entry(&self, path: &RelPath) -> Result<(), DomainError>;
    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, DomainError>;
    async fn get_backlinks(&self, path: &RelPath) -> Result<Vec<BacklinkEntry>, DomainError>;
    async fn list_broken_links(&self) -> Result<Vec<BrokenLinkEntry>, DomainError>;
}

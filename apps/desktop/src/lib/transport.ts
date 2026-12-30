import { invoke } from '@tauri-apps/api/core';
import type {
  ApiError,
  AppSettings,
  AssetImportResult,
  BacklinkEntry,
  BoardPayload,
  BrokenLinkEntry,
  DocumentLinksPayload,
  DocumentPayload,
  ErrorCode,
  ExportRequest,
  ExportResult,
  FileNode,
  FrontmatterPatch,
  InternalLinkRef,
  MetadataFacets,
  NoteCompletion,
  PatchedFrontmatterPayload,
  ProjectSummary,
  RebuildIndexResult,
  RecoveryEntry,
  RecoveryResolution,
  RecoveryResolutionResult,
  SaveDocumentResult,
  SearchHit,
  SearchQuery,
  SyncConflictStrategy,
  SyncRunSummary,
  SyncStatusPayload,
  VersionContentPayload,
  VersionSnapshot,
} from '@papyrion/shared';

/** `create_board` output contract (`docs/CONTRACTS.md §2`). */
export interface CreatedBoard {
  path: string;
  content: string;
  sha256: string;
}

export interface RenameOrMovePayload {
  updatedReferencingFiles: string[];
}

/**
 * Typed abstraction over the desktop IPC layer (Tauri invoke) so stores and
 * components can be tested with an injected fake transport in jsdom.
 */
export interface TransportClient {
  // Projects & Explorer
  listProjects(): Promise<ProjectSummary[]>;
  createLocalProject(name: string, rootPath: string): Promise<ProjectSummary>;
  openLocalProject(rootPath: string): Promise<ProjectSummary>;
  connectRemoteProject(
    serverUrl: string,
    token: string,
    remoteProjectId: string,
    localCachePath: string,
  ): Promise<ProjectSummary>;
  removeProjectFromRegistry(projectId: string): Promise<void>;
  listProjectTree(projectId: string): Promise<FileNode[]>;
  createFolder(projectId: string, path: string): Promise<FileNode>;
  createDocument(projectId: string, path: string, title?: string): Promise<DocumentPayload>;
  /** Creates a note in `folder` (`''` = root) with a file name derived from `title`. */
  createNote(projectId: string, folder: string, title: string): Promise<DocumentPayload>;
  createBoard(projectId: string, path: string): Promise<CreatedBoard>;
  renameOrMoveEntry(
    projectId: string,
    fromPath: string,
    toPath: string,
    updateReferences: boolean,
  ): Promise<RenameOrMovePayload>;
  deleteEntry(projectId: string, path: string): Promise<void>;

  // Documents, Frontmatter & Boards
  readDocument(projectId: string, path: string): Promise<DocumentPayload>;
  writeDocument(
    projectId: string,
    path: string,
    content: string,
    expectedSha256?: string,
  ): Promise<SaveDocumentResult>;
  patchDocumentFrontmatter(
    rawContent: string,
    patch: FrontmatterPatch,
  ): Promise<PatchedFrontmatterPayload>;
  readBoard(projectId: string, path: string): Promise<BoardPayload>;
  writeBoard(
    projectId: string,
    path: string,
    jsonContent: string,
    expectedSha256?: string,
  ): Promise<SaveDocumentResult>;

  // Recovery & Version History
  writeRecoveryJournal(
    projectId: string,
    docPath: string,
    content: string,
    baseSha256?: string,
  ): Promise<void>;
  clearRecoveryJournal(projectId: string, docPath: string): Promise<void>;
  scanRecoveryEntries(projectId: string): Promise<RecoveryEntry[]>;
  resolveRecovery(
    projectId: string,
    entryId: string,
    resolution: RecoveryResolution,
  ): Promise<RecoveryResolutionResult>;
  listVersions(projectId: string, docPath: string): Promise<VersionSnapshot[]>;
  readVersionContent(
    projectId: string,
    docPath: string,
    snapshotId: string,
  ): Promise<VersionContentPayload>;
  createCheckpoint(projectId: string, docPath: string, label?: string): Promise<VersionSnapshot>;
  restoreVersion(projectId: string, docPath: string, snapshotId: string): Promise<DocumentPayload>;

  // Assets, Links, Search, Export, Sync & Settings
  importAsset(
    projectId: string,
    sourceFilePath: string | undefined,
    fileName: string,
    bytesBase64: string | undefined,
    targetDocPath: string,
  ): Promise<AssetImportResult>;
  getDocumentLinks(
    projectId: string,
    docPath: string,
  ): Promise<{ outgoing: InternalLinkRef[]; backlinks: BacklinkEntry[] }>;
  listBrokenLinks(projectId: string): Promise<BrokenLinkEntry[]>;
  listNoteCompletions(projectId: string, query: string): Promise<NoteCompletion[]>;
  searchDocuments(query: SearchQuery): Promise<SearchHit[]>;
  listMetadataFacets(projectId: string): Promise<MetadataFacets>;
  rebuildProjectIndex(projectId: string): Promise<RebuildIndexResult>;
  exportArtifact(request: ExportRequest): Promise<ExportResult>;
  syncProjectNow(projectId: string): Promise<SyncRunSummary>;
  getSyncStatus(projectId: string): Promise<SyncStatusPayload>;
  resolveSyncConflict(
    projectId: string,
    conflictId: string,
    strategy: SyncConflictStrategy,
    mergedContent?: string,
  ): Promise<void>;
  getAppSettings(): Promise<AppSettings>;
  saveAppSettings(settings: AppSettings): Promise<AppSettings>;
  confirmAppClose(): Promise<void>;
}

export function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

const ERROR_CODES: ErrorCode[] = [
  'VALIDATION_ERROR',
  'PATH_OUTSIDE_PROJECT',
  'NOT_FOUND',
  'ALREADY_EXISTS',
  'CONFLICT',
  'INVALID_FRONTMATTER',
  'UNAUTHORIZED',
  'FORBIDDEN',
  'STORAGE_IO_ERROR',
  'EXPORT_ERROR',
  'SYNC_ERROR',
  'INTERNAL_ERROR',
];

function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === 'string' && (ERROR_CODES as string[]).includes(value);
}

/** Converts an unknown rejection (Tauri ApiError or Error) into an ApiError. */
export function normalizeApiError(error: unknown): ApiError {
  if (typeof error === 'object' && error !== null) {
    const candidate = error as { code?: unknown; message?: unknown; retryable?: unknown; details?: unknown };
    if (isErrorCode(candidate.code) && typeof candidate.message === 'string') {
      return {
        code: candidate.code,
        message: candidate.message,
        retryable: Boolean(candidate.retryable),
        details:
          typeof candidate.details === 'object' && candidate.details !== null
            ? (candidate.details as Record<string, unknown>)
            : undefined,
      };
    }
    if (typeof candidate.message === 'string') {
      return {
        code: 'INTERNAL_ERROR',
        message: candidate.message,
        retryable: false,
      };
    }
  }
  if (typeof error === 'string') {
    return { code: 'INTERNAL_ERROR', message: error, retryable: false };
  }
  return { code: 'INTERNAL_ERROR', message: 'Unexpected error', retryable: false };
}

export function errorMessage(error: unknown): string {
  return normalizeApiError(error).message;
}

export class TauriTransportClient implements TransportClient {
  async listProjects(): Promise<ProjectSummary[]> {
    return invoke<ProjectSummary[]>('list_projects');
  }

  async createLocalProject(name: string, rootPath: string): Promise<ProjectSummary> {
    return invoke<ProjectSummary>('create_local_project', { name, rootPath });
  }

  async openLocalProject(rootPath: string): Promise<ProjectSummary> {
    return invoke<ProjectSummary>('open_local_project', { rootPath });
  }

  async connectRemoteProject(
    serverUrl: string,
    token: string,
    remoteProjectId: string,
    localCachePath: string,
  ): Promise<ProjectSummary> {
    return invoke<ProjectSummary>('connect_remote_project', {
      serverUrl,
      token,
      remoteProjectId,
      localCachePath,
    });
  }

  async removeProjectFromRegistry(projectId: string): Promise<void> {
    await invoke<void>('remove_project_from_registry', { projectId });
  }

  async listProjectTree(projectId: string): Promise<FileNode[]> {
    return invoke<FileNode[]>('list_project_tree', { projectId });
  }

  async createFolder(projectId: string, path: string): Promise<FileNode> {
    return invoke<FileNode>('create_folder', { projectId, path });
  }

  async createDocument(projectId: string, path: string, title?: string): Promise<DocumentPayload> {
    return invoke<DocumentPayload>('create_document', { projectId, path, title: title ?? null });
  }

  async createNote(projectId: string, folder: string, title: string): Promise<DocumentPayload> {
    return invoke<DocumentPayload>('create_note', { projectId, folder, title });
  }

  async createBoard(projectId: string, path: string): Promise<CreatedBoard> {
    return invoke<CreatedBoard>('create_board', { projectId, path });
  }

  async renameOrMoveEntry(
    projectId: string,
    fromPath: string,
    toPath: string,
    updateReferences: boolean,
  ): Promise<RenameOrMovePayload> {
    return invoke<RenameOrMovePayload>('rename_or_move_entry', {
      projectId,
      fromPath,
      toPath,
      updateReferences,
    });
  }

  async deleteEntry(projectId: string, path: string): Promise<void> {
    await invoke<void>('delete_entry', { projectId, path });
  }

  async readDocument(projectId: string, path: string): Promise<DocumentPayload> {
    return invoke<DocumentPayload>('read_document', { projectId, path });
  }

  async writeDocument(
    projectId: string,
    path: string,
    content: string,
    expectedSha256?: string,
  ): Promise<SaveDocumentResult> {
    return invoke<SaveDocumentResult>('write_document', {
      projectId,
      path,
      content,
      expectedSha256: expectedSha256 ?? null,
    });
  }

  async patchDocumentFrontmatter(
    rawContent: string,
    patch: FrontmatterPatch,
  ): Promise<PatchedFrontmatterPayload> {
    return invoke<PatchedFrontmatterPayload>('patch_document_frontmatter', { rawContent, patch });
  }

  async readBoard(projectId: string, path: string): Promise<BoardPayload> {
    return invoke<BoardPayload>('read_board', { projectId, path });
  }

  async writeBoard(
    projectId: string,
    path: string,
    jsonContent: string,
    expectedSha256?: string,
  ): Promise<SaveDocumentResult> {
    return invoke<SaveDocumentResult>('write_board', {
      projectId,
      path,
      jsonContent,
      expectedSha256: expectedSha256 ?? null,
    });
  }

  async writeRecoveryJournal(
    projectId: string,
    docPath: string,
    content: string,
    baseSha256?: string,
  ): Promise<void> {
    await invoke<void>('write_recovery_journal', {
      projectId,
      docPath,
      content,
      baseSha256: baseSha256 ?? null,
    });
  }

  async clearRecoveryJournal(projectId: string, docPath: string): Promise<void> {
    await invoke<void>('clear_recovery_journal', { projectId, docPath });
  }

  async scanRecoveryEntries(projectId: string): Promise<RecoveryEntry[]> {
    return invoke<RecoveryEntry[]>('scan_recovery_entries', { projectId });
  }

  async resolveRecovery(
    projectId: string,
    entryId: string,
    resolution: RecoveryResolution,
  ): Promise<RecoveryResolutionResult> {
    return invoke<RecoveryResolutionResult>('resolve_recovery', {
      projectId,
      entryId,
      resolution,
    });
  }

  async listVersions(projectId: string, docPath: string): Promise<VersionSnapshot[]> {
    return invoke<VersionSnapshot[]>('list_versions', { projectId, docPath });
  }

  async readVersionContent(
    projectId: string,
    docPath: string,
    snapshotId: string,
  ): Promise<VersionContentPayload> {
    return invoke<VersionContentPayload>('read_version_content', {
      projectId,
      docPath,
      snapshotId,
    });
  }

  async createCheckpoint(
    projectId: string,
    docPath: string,
    label?: string,
  ): Promise<VersionSnapshot> {
    return invoke<VersionSnapshot>('create_checkpoint', {
      projectId,
      docPath,
      label: label ?? null,
    });
  }

  async restoreVersion(
    projectId: string,
    docPath: string,
    snapshotId: string,
  ): Promise<DocumentPayload> {
    return invoke<DocumentPayload>('restore_version', { projectId, docPath, snapshotId });
  }

  async importAsset(
    projectId: string,
    sourceFilePath: string | undefined,
    fileName: string,
    bytesBase64: string | undefined,
    targetDocPath: string,
  ): Promise<AssetImportResult> {
    return invoke<AssetImportResult>('import_asset', {
      projectId,
      sourceFilePath: sourceFilePath ?? null,
      fileName,
      bytesBase64: bytesBase64 ?? null,
      targetDocPath,
    });
  }

  async getDocumentLinks(
    projectId: string,
    docPath: string,
  ): Promise<{ outgoing: InternalLinkRef[]; backlinks: BacklinkEntry[] }> {
    return invoke<DocumentLinksPayload>('get_document_links', { projectId, docPath });
  }

  async listBrokenLinks(projectId: string): Promise<BrokenLinkEntry[]> {
    return invoke<BrokenLinkEntry[]>('list_broken_links', { projectId });
  }

  async listNoteCompletions(projectId: string, query: string): Promise<NoteCompletion[]> {
    return invoke<NoteCompletion[]>('list_note_completions', { projectId, query });
  }

  async searchDocuments(query: SearchQuery): Promise<SearchHit[]> {
    return invoke<SearchHit[]>('search_documents', { query });
  }

  async listMetadataFacets(projectId: string): Promise<MetadataFacets> {
    return invoke<MetadataFacets>('list_metadata_facets', { projectId });
  }

  async rebuildProjectIndex(projectId: string): Promise<RebuildIndexResult> {
    return invoke<RebuildIndexResult>('rebuild_project_index', { projectId });
  }

  async exportArtifact(request: ExportRequest): Promise<ExportResult> {
    return invoke<ExportResult>('export_artifact', { request });
  }

  async syncProjectNow(projectId: string): Promise<SyncRunSummary> {
    return invoke<SyncRunSummary>('sync_project_now', { projectId });
  }

  async getSyncStatus(projectId: string): Promise<SyncStatusPayload> {
    return invoke<SyncStatusPayload>('get_sync_status', { projectId });
  }

  async resolveSyncConflict(
    projectId: string,
    conflictId: string,
    strategy: SyncConflictStrategy,
    mergedContent?: string,
  ): Promise<void> {
    await invoke<void>('resolve_sync_conflict', {
      projectId,
      conflictId,
      strategy,
      mergedContent: mergedContent ?? null,
    });
  }

  async getAppSettings(): Promise<AppSettings> {
    return invoke<AppSettings>('get_app_settings');
  }

  async saveAppSettings(settings: AppSettings): Promise<AppSettings> {
    return invoke<AppSettings>('save_app_settings', { settings });
  }

  async confirmAppClose(): Promise<void> {
    await invoke<void>('confirm_app_close');
  }
}

let activeTransport: TransportClient = new TauriTransportClient();

export function getTransport(): TransportClient {
  return activeTransport;
}

export function setTransport(transport: TransportClient): void {
  activeTransport = transport;
}

export function resetTransport(): void {
  activeTransport = new TauriTransportClient();
}

export type { DocumentMetadata } from '@papyrion/shared';

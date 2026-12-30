// Mirrors of the canonical Rust contracts (`docs/CONTRACTS.md §1`).
// All JSON payloads use camelCase; project-relative paths are POSIX strings.

export type ProjectMode = 'local' | 'remote';

export interface ProjectSummary {
  id: string;
  name: string;
  mode: ProjectMode;
  rootPath: string;
  remoteUrl?: string;
  remoteProjectId?: string;
  lastOpenedAt?: string;
  createdAt: string;
}

export interface VersionHistoryConfig {
  autoIntervalSeconds: number;
  maxAutoSnapshotsPerDoc: number;
  maxStorageBytesPerProject: number;
}

export interface ProjectConfig {
  schemaVersion: number;
  id: string;
  name: string;
  createdAt: string;
  assetsDir: string;
  boardsDir: string;
  defaultStatus: string;
  versionHistory: VersionHistoryConfig;
}

export type FileKind = 'folder' | 'markdown' | 'excalidraw' | 'image' | 'video' | 'audio' | 'other';

export interface FileNode {
  name: string;
  path: string;
  kind: FileKind;
  sizeBytes?: number;
  modifiedAt?: string;
  children?: FileNode[];
}

export type FrontmatterValue =
  | null
  | boolean
  | number
  | string
  | FrontmatterValue[]
  | { [key: string]: FrontmatterValue };

export interface DocumentMetadata {
  id?: string;
  title?: string;
  description?: string;
  created?: string;
  updated?: string;
  tags: string[];
  status?: string;
  customFields: Array<[string, FrontmatterValue]>;
  parseError?: string;
}

export interface DocumentPayload {
  projectId: string;
  path: string;
  rawContent: string;
  bodyContent: string;
  metadata: DocumentMetadata;
  sha256: string;
  modifiedAt: string;
  sizeBytes: number;
}

export interface FrontmatterPatch {
  set: Array<[string, FrontmatterValue]>;
  remove: string[];
}

export interface SaveDocumentResult {
  path: string;
  sha256: string;
  modifiedAt: string;
  sizeBytes: number;
  autoSnapshotCreated: boolean;
}

export type RecoveryReason = 'unsaved_journal' | 'interrupted_write';

export interface RecoveryEntry {
  id: string;
  projectId: string;
  docPath: string;
  reason: RecoveryReason;
  baseSha256?: string;
  recoveredSha256: string;
  diskSha256?: string;
  updatedAt: string;
  recoveredContent: string;
  diskContent?: string;
  corrupted: boolean;
}

export type RecoveryResolution = 'restore_recovered' | 'keep_disk' | 'save_as_copy';

export type SnapshotKind = 'checkpoint' | 'auto_interval' | 'pre_restore' | 'recovery';

export interface VersionSnapshot {
  id: string;
  docPath: string;
  kind: SnapshotKind;
  label?: string;
  contentSha256: string;
  byteSize: number;
  createdAt: string;
}

export interface InternalLinkRef {
  rawText: string;
  targetPath?: string;
  targetId?: string;
  heading?: string;
  alias?: string;
  line: number;
  isEmbed: boolean;
  isBroken: boolean;
}

export interface BacklinkEntry {
  sourcePath: string;
  sourceTitle: string;
  line: number;
  excerpt: string;
}

export interface BrokenLinkEntry {
  sourcePath: string;
  sourceTitle: string;
  rawText: string;
  line: number;
}

export interface CustomPropertyFilter {
  key: string;
  value: string;
}

export interface SearchFilter {
  projectIds?: string[];
  tags?: string[];
  status?: string;
  customProperty?: CustomPropertyFilter;
  updatedAfter?: string;
  updatedBefore?: string;
}

export interface SearchQuery {
  text: string;
  filter?: SearchFilter;
  limit?: number;
}

export type MatchedField = 'title' | 'filename' | 'content' | 'metadata';

export interface SearchHit {
  projectId: string;
  projectName: string;
  path: string;
  title: string;
  excerpt: string;
  tags: string[];
  status?: string;
  score: number;
  matchedIn: MatchedField[];
}

export type ExportFormat = 'markdown' | 'html' | 'pdf' | 'project_zip';
export type PaperSize = 'A4' | 'A5' | 'Letter' | 'Legal';
export type PageOrientation = 'portrait' | 'landscape';

export interface PdfLayoutOptions {
  paperSize: PaperSize;
  orientation: PageOrientation;
  marginTopMm: number;
  marginRightMm: number;
  marginBottomMm: number;
  marginLeftMm: number;
  includeHeaderFooter: boolean;
}

export interface HtmlExportOptions {
  selfContained: boolean;
  includeToc: boolean;
}

export interface MarkdownExportOptions {
  bundleAssets: boolean;
  convertWikilinks: boolean;
}

export interface ProjectZipOptions {
  includeGitFolder: boolean;
  includeVersionHistory: boolean;
}

export interface ExportRequest {
  projectId: string;
  docPath?: string;
  format: ExportFormat;
  outputPath: string;
  pdf?: PdfLayoutOptions;
  html?: HtmlExportOptions;
  markdown?: MarkdownExportOptions;
  projectZip?: ProjectZipOptions;
}

export interface ExportResult {
  outputPath: string;
  format: ExportFormat;
  bytesWritten: number;
  warnings: string[];
  fallbackPrintHtmlPath?: string;
}

export type ThemeMode = 'dark' | 'light';
export type Language = 'en' | 'es';
export type ReadingFontFamily =
  | 'newsreader'
  | 'literata'
  | 'source-serif-4'
  | 'instrument-sans'
  | 'ibm-plex-sans'
  | 'jetbrains-mono'
  | 'ibm-plex-mono';
export type CodeBlockTheme = 'editorial-dark' | 'editorial-light' | 'match-ui';

export interface ReadingPreferences {
  fontFamily: ReadingFontFamily;
  fontSizePx: number;
  contentWidthPx: number;
  lineHeight: number;
  paragraphSpacingEm: number;
  codeTheme: CodeBlockTheme;
  codeFontSizePx: number;
}

export interface AppSettings {
  language: Language;
  theme: ThemeMode;
  /** Whole-interface zoom factor (0.5 = 50%, 1 = 100%, 2 = 200%). */
  uiZoom: number;
  reading: ReadingPreferences;
  autosaveDebounceMs: number;
  lastActiveProjectId?: string;
  sidebarWidthPx: number;
  inspectorWidthPx: number;
  chromiumPath?: string;
}

export type ErrorCode =
  | 'VALIDATION_ERROR'
  | 'PATH_OUTSIDE_PROJECT'
  | 'NOT_FOUND'
  | 'ALREADY_EXISTS'
  | 'CONFLICT'
  | 'INVALID_FRONTMATTER'
  | 'UNAUTHORIZED'
  | 'FORBIDDEN'
  | 'STORAGE_IO_ERROR'
  | 'EXPORT_ERROR'
  | 'SYNC_ERROR'
  | 'INTERNAL_ERROR';

export interface ApiError {
  code: ErrorCode;
  message: string;
  details?: Record<string, unknown>;
  retryable: boolean;
}

export interface FileManifestEntry {
  path: string;
  sha256: string;
  sizeBytes: number;
  rev: number;
  updatedAt?: string;
}

export interface SyncManifest {
  serverRev: number;
  files: FileManifestEntry[];
}

export type SyncAction =
  | 'no_op'
  | 'pull_upsert'
  | 'pull_delete'
  | 'push_upsert'
  | 'push_delete'
  | 'conflict';

export type SyncConflictKind =
  | 'both_created'
  | 'both_modified'
  | 'local_modified_remote_deleted'
  | 'local_deleted_remote_modified';

export interface SyncConflict {
  id: string;
  path: string;
  kind: SyncConflictKind;
  baseSha256?: string;
  localSha256?: string;
  remoteSha256?: string;
  remoteContent?: string;
  detectedAt: string;
  resolved: boolean;
}

export type SyncStateStatus = 'local_only' | 'synced' | 'syncing' | 'offline' | 'conflicts';

export interface SyncRunSummary {
  status: SyncStateStatus;
  pulled: number;
  pushed: number;
  deletedLocal: number;
  deletedRemote: number;
  conflicts: number;
  bytesTransferred: number;
  lastSyncedRev: number;
  completedAt: string;
  message?: string;
}

export interface SyncStatusPayload {
  projectId: string;
  status: SyncStateStatus;
  lastSyncedAt?: string;
  lastSyncedRev?: number;
  conflictCount: number;
  conflicts: SyncConflict[];
  pendingUploads: number;
  message?: string;
}

export type SyncConflictStrategy = 'keep_local' | 'keep_remote' | 'keep_both' | 'manual';

export interface AssetImportResult {
  assetRelPath: string;
  markdownRelPath: string;
  kind: FileKind;
}

export interface BoardPayload {
  path: string;
  jsonContent: string;
  sha256: string;
}

export interface RecoveryResolutionResult {
  resolvedPath: string;
}

export interface DocumentLinksPayload {
  outgoing: InternalLinkRef[];
  backlinks: BacklinkEntry[];
}

export interface NoteCompletion {
  path: string;
  title: string;
  id?: string;
}

export interface MetadataFacets {
  tags: string[];
  statuses: string[];
  customKeys: string[];
}

export interface RebuildIndexResult {
  indexedDocs: number;
  durationMs: number;
}

export interface VersionContentPayload {
  snapshot: VersionSnapshot;
  content: string;
}

export interface PatchedFrontmatterPayload {
  rawContent: string;
  bodyContent: string;
  metadata: DocumentMetadata;
}

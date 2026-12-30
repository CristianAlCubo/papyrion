import { vi } from 'vitest';
import type { TransportClient } from '../lib/transport';

/**
 * Creates a fully-typed TransportClient fake where every method rejects until
 * overridden, making tests explicit about which IPC calls they exercise.
 */
export function createMockTransport(overrides: Partial<TransportClient> = {}): TransportClient {
  const missing = (): Promise<never> => Promise.reject(new Error('transport method not mocked'));
  const base: TransportClient = {
    listProjects: vi.fn(missing),
    createLocalProject: vi.fn(missing),
    openLocalProject: vi.fn(missing),
    connectRemoteProject: vi.fn(missing),
    removeProjectFromRegistry: vi.fn(missing),
    listProjectTree: vi.fn(missing),
    createFolder: vi.fn(missing),
    createDocument: vi.fn(missing),
    createNote: vi.fn(missing),
    createBoard: vi.fn(missing),
    renameOrMoveEntry: vi.fn(missing),
    deleteEntry: vi.fn(missing),
    readDocument: vi.fn(missing),
    writeDocument: vi.fn(missing),
    patchDocumentFrontmatter: vi.fn(missing),
    readBoard: vi.fn(missing),
    writeBoard: vi.fn(missing),
    writeRecoveryJournal: vi.fn(missing),
    clearRecoveryJournal: vi.fn(missing),
    scanRecoveryEntries: vi.fn(missing),
    resolveRecovery: vi.fn(missing),
    listVersions: vi.fn(missing),
    readVersionContent: vi.fn(missing),
    createCheckpoint: vi.fn(missing),
    restoreVersion: vi.fn(missing),
    importAsset: vi.fn(missing),
    getDocumentLinks: vi.fn(missing),
    listBrokenLinks: vi.fn(missing),
    listNoteCompletions: vi.fn(missing),
    searchDocuments: vi.fn(missing),
    listMetadataFacets: vi.fn(missing),
    rebuildProjectIndex: vi.fn(missing),
    exportArtifact: vi.fn(missing),
    syncProjectNow: vi.fn(missing),
    getSyncStatus: vi.fn(missing),
    resolveSyncConflict: vi.fn(missing),
    getAppSettings: vi.fn(missing),
    saveAppSettings: vi.fn(missing),
    confirmAppClose: vi.fn(missing),
  };
  return Object.assign(base, overrides);
}

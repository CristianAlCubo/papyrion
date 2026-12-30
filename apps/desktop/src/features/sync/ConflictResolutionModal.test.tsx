import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentPayload, ProjectSummary, SyncConflict, SyncStatusPayload } from '@papyrion/shared';
import { ConflictResolutionModal } from './ConflictResolutionModal';
import { useSyncStore } from '../../stores/useSyncStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const PROJECT: ProjectSummary = {
  id: 'p-remote',
  name: 'Remote Project',
  mode: 'remote',
  rootPath: '/tmp/remote-project',
  remoteUrl: 'https://notes.example.com',
  remoteProjectId: 'remote-1',
  createdAt: '2026-01-01T00:00:00Z',
  lastOpenedAt: '2026-01-02T00:00:00Z',
};

const CONFLICT: SyncConflict = {
  id: 'conflict-1',
  path: 'Notes/Architecture.md',
  kind: 'both_modified',
  baseSha256: 'base-sha',
  localSha256: 'local-sha',
  remoteSha256: 'remote-sha',
  remoteContent: 'Remote paragraph text',
  detectedAt: '2026-01-02T03:04:05Z',
  resolved: false,
};

function makeLocalDoc(raw: string): DocumentPayload {
  return {
    projectId: PROJECT.id,
    path: CONFLICT.path,
    rawContent: raw,
    bodyContent: `\n${raw}`,
    metadata: { tags: [], customFields: [] },
    sha256: 'local-sha',
    modifiedAt: '2026-01-02T03:00:00Z',
    sizeBytes: raw.length,
  };
}

function seedConflict(conflict: SyncConflict = CONFLICT) {
  const status: SyncStatusPayload = {
    projectId: PROJECT.id,
    status: 'conflicts',
    conflictCount: 1,
    conflicts: [conflict],
    pendingUploads: 0,
  };
  useWorkspaceStore.setState({
    projects: [PROJECT],
    activeProject: PROJECT,
    tree: [],
    selectedPath: conflict.path,
  });
  const localText = 'Local paragraph text';
  useDocumentStore.setState({
    activeDocument: makeLocalDoc(localText),
    projectId: PROJECT.id,
    path: conflict.path,
    rawContent: localText,
    bodyContent: `\n${localText}`,
    metadata: { tags: [], customFields: [] },
    savedContent: localText,
    savedSha256: 'local-sha',
    saveStatus: 'saved',
    loading: false,
  });
  useSyncStore.setState({
    statusByProject: { [PROJECT.id]: status },
    conflictModalOpen: true,
    selectedConflictId: null,
    syncing: false,
    error: null,
  });
}

describe('ConflictResolutionModal', () => {
  beforeEach(() => {
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    useSyncStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    useSyncStore.getState().reset();
    resetTransport();
  });

  it('shows the conflict path, kind and local vs remote diff', () => {
    seedConflict();
    setTransport(createMockTransport());
    render(<ConflictResolutionModal />);

    expect(screen.getByText(CONFLICT.path)).toBeInTheDocument();
    expect(screen.getByText('Both modified')).toBeInTheDocument();
    expect(screen.getByText('Local Version')).toBeInTheDocument();
    expect(screen.getByText('Remote Version')).toBeInTheDocument();
    expect(screen.getByText('Local paragraph text')).toBeInTheDocument();
    expect(screen.getByText('Remote paragraph text')).toBeInTheDocument();
    expect(screen.getByTestId('diff-viewer')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Keep Local' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Keep Remote' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Keep Both' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Manual Merge' })).toBeInTheDocument();
    expect(screen.getAllByText(/Pre-Restore backup/).length).toBeGreaterThan(0);
  });

  it('dispatches all four resolution strategies', async () => {
    const resolveSyncConflict = vi.fn(async () => undefined);

    // keep_local
    setTransport(createMockTransport({ resolveSyncConflict }));
    seedConflict();
    let view = render(<ConflictResolutionModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Keep Local' }));
    await waitFor(() =>
      expect(resolveSyncConflict).toHaveBeenCalledWith(
        PROJECT.id,
        CONFLICT.id,
        'keep_local',
        undefined,
      ),
    );
    view.unmount();

    // keep_remote
    resolveSyncConflict.mockClear();
    seedConflict();
    view = render(<ConflictResolutionModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Keep Remote' }));
    await waitFor(() =>
      expect(resolveSyncConflict).toHaveBeenCalledWith(
        PROJECT.id,
        CONFLICT.id,
        'keep_remote',
        undefined,
      ),
    );
    view.unmount();

    // keep_both
    resolveSyncConflict.mockClear();
    seedConflict();
    view = render(<ConflictResolutionModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Keep Both' }));
    await waitFor(() =>
      expect(resolveSyncConflict).toHaveBeenCalledWith(
        PROJECT.id,
        CONFLICT.id,
        'keep_both',
        undefined,
      ),
    );
    view.unmount();

    // manual with mergedContent
    resolveSyncConflict.mockClear();
    seedConflict();
    render(<ConflictResolutionModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Manual Merge' }));
    const textarea = await screen.findByLabelText('Merged content');
    expect(textarea).toHaveValue('Local paragraph text');
    fireEvent.change(textarea, { target: { value: 'Merged paragraph text' } });
    fireEvent.click(screen.getByRole('button', { name: /Apply Merge/i }));
    await waitFor(() =>
      expect(resolveSyncConflict).toHaveBeenCalledWith(
        PROJECT.id,
        CONFLICT.id,
        'manual',
        'Merged paragraph text',
      ),
    );
  });

  it('keeps the conflict intact and shows an error when resolution fails', async () => {
    const resolveSyncConflict = vi.fn(async () => {
      throw { code: 'SYNC_ERROR', message: 'server unavailable', retryable: true };
    });
    setTransport(createMockTransport({ resolveSyncConflict }));
    seedConflict();

    render(<ConflictResolutionModal />);
    fireEvent.click(screen.getByRole('button', { name: 'Keep Local' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('server unavailable');
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(useSyncStore.getState().statusByProject[PROJECT.id]?.conflicts).toHaveLength(1);
    expect(screen.getByRole('button', { name: 'Keep Local' })).toBeInTheDocument();
  });
});

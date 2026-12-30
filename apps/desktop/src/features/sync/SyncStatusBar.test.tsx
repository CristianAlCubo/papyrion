import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ProjectSummary, SyncRunSummary, SyncStatusPayload } from '@papyrion/shared';
import { SyncStatusBar } from './SyncStatusBar';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useSyncStore } from '../../stores/useSyncStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const LOCAL_PROJECT: ProjectSummary = {
  id: 'local-1',
  name: 'Local Project',
  mode: 'local',
  rootPath: '/tmp/local-project',
  createdAt: '2026-01-01T00:00:00Z',
};

const REMOTE_PROJECT: ProjectSummary = {
  id: 'remote-1',
  name: 'Remote Project',
  mode: 'remote',
  rootPath: '/tmp/remote-project',
  remoteUrl: 'https://notes.example.com',
  remoteProjectId: 'server-project-1',
  createdAt: '2026-01-01T00:00:00Z',
};

function statusPayload(overrides: Partial<SyncStatusPayload>): SyncStatusPayload {
  return {
    projectId: REMOTE_PROJECT.id,
    status: 'synced',
    conflictCount: 0,
    conflicts: [],
    pendingUploads: 0,
    ...overrides,
  };
}

function seedRemote(status: SyncStatusPayload, syncing = false) {
  useWorkspaceStore.setState({
    projects: [REMOTE_PROJECT],
    activeProject: REMOTE_PROJECT,
    tree: [],
  });
  useSyncStore.setState({
    statusByProject: { [REMOTE_PROJECT.id]: status },
    syncing,
    error: null,
  });
}

describe('SyncStatusBar', () => {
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

  it('shows Local Only for local projects without sync actions', () => {
    useWorkspaceStore.setState({
      projects: [LOCAL_PROJECT],
      activeProject: LOCAL_PROJECT,
      tree: [],
    });
    render(<SyncStatusBar />);

    expect(screen.getByText('Local Only')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Sync Now/i })).not.toBeInTheDocument();
  });

  it('renders Synced state and triggers manual Sync Now', async () => {
    seedRemote(statusPayload({ status: 'synced' }));
    const syncProjectNow = vi.fn(
      async (): Promise<SyncRunSummary> => ({
        status: 'synced',
        pulled: 0,
        pushed: 0,
        deletedLocal: 0,
        deletedRemote: 0,
        conflicts: 0,
        bytesTransferred: 0,
        lastSyncedRev: 4,
        completedAt: '2026-01-03T00:00:00Z',
      }),
    );
    const getSyncStatus = vi.fn(async () => statusPayload({ status: 'synced' }));
    setTransport(createMockTransport({ syncProjectNow, getSyncStatus }));

    render(<SyncStatusBar />);
    expect(screen.getByText('Synced')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Sync Now/i }));
    await waitFor(() => expect(syncProjectNow).toHaveBeenCalledWith(REMOTE_PROJECT.id));
    await waitFor(() => expect(useSyncStore.getState().syncing).toBe(false));
    expect(screen.getByText('Synced')).toBeInTheDocument();
  });

  it('shows Syncing... while a sync is in progress', () => {
    seedRemote(statusPayload({ status: 'syncing' }), true);
    setTransport(createMockTransport());
    render(<SyncStatusBar />);

    expect(screen.getByText('Syncing...')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Sync Now/i })).toBeDisabled();
  });

  it('shows Offline without error spam', () => {
    seedRemote(statusPayload({ status: 'offline', message: 'fetch manifest failed' }));
    setTransport(createMockTransport());
    render(<SyncStatusBar />);

    expect(screen.getByText('Offline')).toBeInTheDocument();
    expect(screen.getByTestId('sync-status')).toHaveAttribute('data-status', 'offline');
  });

  it('shows conflict count and opens ConflictResolutionModal when clicked', () => {
    seedRemote(
      statusPayload({
        status: 'conflicts',
        conflictCount: 2,
        conflicts: [
          {
            id: 'c1',
            path: 'Notes/A.md',
            kind: 'both_modified',
            detectedAt: '2026-01-02T00:00:00Z',
            resolved: false,
          },
          {
            id: 'c2',
            path: 'Notes/B.md',
            kind: 'both_created',
            detectedAt: '2026-01-02T00:00:01Z',
            resolved: false,
          },
        ],
      }),
    );
    setTransport(createMockTransport());
    render(<SyncStatusBar />);

    const button = screen.getByTestId('sync-conflicts-button');
    expect(button).toHaveTextContent('2 Conflicts');
    expect(useSyncStore.getState().conflictModalOpen).toBe(false);
    fireEvent.click(button);
    expect(useSyncStore.getState().conflictModalOpen).toBe(true);
  });
});

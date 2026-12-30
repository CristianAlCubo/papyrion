import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ProjectSummary, SyncStatusPayload } from '@papyrion/shared';
import { ConnectRemoteModal } from './ConnectRemoteModal';
import { useSyncStore } from '../../stores/useSyncStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const CONNECTED_PROJECT: ProjectSummary = {
  id: 'p-remote',
  name: 'Remote Notes',
  mode: 'remote',
  rootPath: '/tmp/cache/remote',
  remoteUrl: 'https://notes.example.com',
  remoteProjectId: 'remote-1',
  createdAt: '2026-01-01T00:00:00Z',
  lastOpenedAt: '2026-01-02T00:00:00Z',
};

function jsonResponse(body: unknown, ok = true, status = 200): Response {
  return {
    ok,
    status,
    json: async () => body,
  } as Response;
}

describe('ConnectRemoteModal', () => {
  beforeEach(() => {
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    useSyncStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    useSyncStore.getState().reset();
    resetTransport();
  });

  it('logs in, lists remote projects, and connects a remote working copy', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.endsWith('/api/v1/auth/login')) {
        expect(init?.method).toBe('POST');
        expect(JSON.parse(String(init?.body))).toEqual({
          username: 'ada',
          password: 'secret',
        });
        return jsonResponse({
          token: 'tok-123',
          user: { id: 'u1', username: 'ada', createdAt: '2026-01-01T00:00:00Z' },
          expiresAt: '2026-02-01T00:00:00Z',
        });
      }
      if (url.endsWith('/api/v1/projects') && (init?.method ?? 'GET') === 'GET') {
        expect((init?.headers as Record<string, string>)?.Authorization).toBe('Bearer tok-123');
        return jsonResponse([
          {
            id: 'remote-1',
            name: 'Remote Notes',
            ownerUserId: 'u1',
            currentRev: 3,
            createdAt: '2026-01-01T00:00:00Z',
          },
        ]);
      }
      return jsonResponse({ message: 'unexpected request' }, false, 404);
    });
    vi.stubGlobal('fetch', fetchMock);

    const connectRemoteProject = vi.fn(async () => CONNECTED_PROJECT);
    const listProjects = vi.fn(async () => [CONNECTED_PROJECT]);
    const listProjectTree = vi.fn(async () => []);
    const getSyncStatus = vi.fn(
      async (): Promise<SyncStatusPayload> => ({
        projectId: CONNECTED_PROJECT.id,
        status: 'synced',
        conflictCount: 0,
        conflicts: [],
        pendingUploads: 0,
      }),
    );
    setTransport(
      createMockTransport({
        connectRemoteProject,
        listProjects,
        listProjectTree,
        getSyncStatus,
      }),
    );
    const onClose = vi.fn();

    render(<ConnectRemoteModal open onClose={onClose} />);
    fireEvent.change(screen.getByLabelText('Server URL'), {
      target: { value: 'https://notes.example.com/' },
    });
    fireEvent.change(screen.getByLabelText('Username'), { target: { value: 'ada' } });
    fireEvent.change(screen.getByLabelText('Password'), { target: { value: 'secret' } });
    fireEvent.click(screen.getByRole('button', { name: /Log In & List Projects/i }));

    await waitFor(() =>
      expect(screen.getByLabelText('Remote project')).toHaveValue('remote-1'),
    );
    expect(screen.getByRole('option', { name: /Remote Notes/ })).toBeInTheDocument();
    expect(screen.getByText('Signed in as ada.')).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText('Local cache folder'), {
      target: { value: '/tmp/cache/remote' },
    });
    fireEvent.click(screen.getByRole('button', { name: /^Connect$/ }));

    await waitFor(() =>
      expect(connectRemoteProject).toHaveBeenCalledWith(
        'https://notes.example.com',
        'tok-123',
        'remote-1',
        '/tmp/cache/remote',
      ),
    );
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(useWorkspaceStore.getState().activeProject?.id).toBe(CONNECTED_PROJECT.id);
  });

  it('uses a bearer token directly and creates a new remote project', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.endsWith('/api/v1/projects') && (init?.method ?? 'GET') === 'GET') {
        return jsonResponse([]);
      }
      if (url.endsWith('/api/v1/projects') && init?.method === 'POST') {
        expect((init?.headers as Record<string, string>)?.Authorization).toBe('Bearer tok-token');
        expect(JSON.parse(String(init?.body))).toEqual({ name: 'Fresh Project' });
        return jsonResponse(
          {
            id: 'remote-9',
            name: 'Fresh Project',
            ownerUserId: 'u1',
            currentRev: 0,
            createdAt: '2026-01-01T00:00:00Z',
          },
          true,
          201,
        );
      }
      return jsonResponse({ message: 'unexpected request' }, false, 404);
    });
    vi.stubGlobal('fetch', fetchMock);
    setTransport(createMockTransport());

    render(<ConnectRemoteModal open onClose={vi.fn()} />);
    fireEvent.change(screen.getByLabelText('Server URL'), {
      target: { value: 'https://notes.example.com' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Bearer Token' }));
    fireEvent.change(screen.getByLabelText('Bearer token'), {
      target: { value: 'tok-token' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Load Projects/i }));

    await waitFor(() =>
      expect(screen.getByLabelText('Remote project')).toHaveValue(''),
    );
    fireEvent.change(screen.getByLabelText('New remote project name'), {
      target: { value: 'Fresh Project' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Create Remote Project/i }));

    await waitFor(() =>
      expect(screen.getByLabelText('Remote project')).toHaveValue('remote-9'),
    );
    expect(screen.getByText(/Created remote project/)).toBeInTheDocument();
  });
});

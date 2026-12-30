import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentPayload, VersionSnapshot } from '@papyrion/shared';
import { VersionHistoryDrawer } from './VersionHistoryDrawer';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

function makeDoc(rawContent: string, sha256 = 'sha-current'): DocumentPayload {
  return {
    projectId: 'p1',
    path: 'Notes/Draft.md',
    rawContent,
    bodyContent: rawContent,
    metadata: { title: 'Draft', tags: [], customFields: [] },
    sha256,
    modifiedAt: '2026-01-05T00:00:00Z',
    sizeBytes: rawContent.length,
  };
}

const SNAPSHOTS: VersionSnapshot[] = [
  {
    id: 'snap-checkpoint',
    docPath: 'Notes/Draft.md',
    kind: 'checkpoint',
    label: 'Before refactor',
    contentSha256: 'sha-cp',
    byteSize: 120,
    createdAt: '2026-01-04T10:00:00Z',
  },
  {
    id: 'snap-auto',
    docPath: 'Notes/Draft.md',
    kind: 'auto_interval',
    contentSha256: 'sha-auto',
    byteSize: 110,
    createdAt: '2026-01-03T10:00:00Z',
  },
  {
    id: 'snap-pre',
    docPath: 'Notes/Draft.md',
    kind: 'pre_restore',
    label: 'Auto-saved before restore',
    contentSha256: 'sha-pre',
    byteSize: 100,
    createdAt: '2026-01-02T10:00:00Z',
  },
  {
    id: 'snap-recovery',
    docPath: 'Notes/Draft.md',
    kind: 'recovery',
    label: 'Discarded unsaved edits',
    contentSha256: 'sha-rec',
    byteSize: 90,
    createdAt: '2026-01-01T10:00:00Z',
  },
];

async function setup() {
  const current = makeDoc('Current document body');
  const restored = makeDoc('Restored snapshot body', 'sha-restored');
  const listVersions = vi.fn(async () => SNAPSHOTS);
  const readVersionContent = vi.fn(async (_projectId: string, _path: string, id: string) => {
    const snapshot = SNAPSHOTS.find((item) => item.id === id) ?? SNAPSHOTS[0];
    if (!snapshot) throw new Error('missing snapshot');
    return { snapshot, content: `Restored snapshot body (${snapshot.id})` };
  });
  const createCheckpoint = vi.fn(async (_projectId: string, _path: string, label?: string) => ({
    id: 'snap-new',
    docPath: 'Notes/Draft.md',
    kind: 'checkpoint' as const,
    label,
    contentSha256: 'sha-new',
    byteSize: 130,
    createdAt: '2026-01-06T10:00:00Z',
  }));
  const restoreVersion = vi.fn(async () => restored);
  setTransport(
    createMockTransport({
      readDocument: vi.fn(async () => current),
      listVersions,
      readVersionContent,
      createCheckpoint,
      restoreVersion,
    }),
  );
  await useDocumentStore.getState().openDocument('p1', 'Notes/Draft.md');
  return { current, restored, listVersions, readVersionContent, createCheckpoint, restoreVersion };
}

describe('VersionHistoryDrawer', () => {
  beforeEach(() => {
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    useDocumentStore.getState().reset();
    resetTransport();
  });

  it('visually distinguishes all four snapshot kinds', async () => {
    await setup();
    render(<VersionHistoryDrawer />);

    await waitFor(() => expect(screen.getByText('Checkpoint')).toBeInTheDocument());
    expect(screen.getByText('Auto Snapshot')).toBeInTheDocument();
    expect(screen.getByText('Pre-Restore Backup')).toBeInTheDocument();
    expect(screen.getByText('Recovery Archive')).toBeInTheDocument();
    expect(screen.getByText('Before refactor')).toBeInTheDocument();

    expect(document.querySelector('.pyr-snapshot-badge--checkpoint')).not.toBeNull();
    expect(document.querySelector('.pyr-snapshot-badge--auto_interval')).not.toBeNull();
    expect(document.querySelector('.pyr-snapshot-badge--pre_restore')).not.toBeNull();
    expect(document.querySelector('.pyr-snapshot-badge--recovery')).not.toBeNull();

    // Newest first ordering.
    const items = screen.getAllByRole('listitem');
    expect(items).toHaveLength(4);
    expect(items[0]?.textContent).toContain('Before refactor');
  });

  it('creates a checkpoint with an optional label and refreshes the list', async () => {
    const { createCheckpoint, listVersions } = await setup();
    render(<VersionHistoryDrawer />);
    await waitFor(() => expect(listVersions).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole('button', { name: /Save Checkpoint/i }));
    const labelInput = await screen.findByLabelText('Checkpoint label');
    fireEvent.change(labelInput, { target: { value: 'Initial draft' } });
    fireEvent.click(screen.getByRole('button', { name: /Create Checkpoint/i }));

    await waitFor(() =>
      expect(createCheckpoint).toHaveBeenCalledWith('p1', 'Notes/Draft.md', 'Initial draft'),
    );
    await waitFor(() => expect(listVersions.mock.calls.length).toBeGreaterThanOrEqual(2));
  });

  it('previews a snapshot and restores it after flushing, refreshing the document store', async () => {
    const { restoreVersion, readVersionContent } = await setup();
    render(<VersionHistoryDrawer />);
    await waitFor(() => expect(screen.getByText('Checkpoint')).toBeInTheDocument());

    fireEvent.click(screen.getByText('Checkpoint'));
    await waitFor(() =>
      expect(readVersionContent).toHaveBeenCalledWith('p1', 'Notes/Draft.md', 'snap-checkpoint'),
    );

    const restoreButton = await screen.findByRole('button', { name: /Restore This Version/i });
    expect(
      screen.getByText(
        'Your current document will be saved as a Pre-Restore backup before restoring.',
      ),
    ).toBeInTheDocument();
    fireEvent.click(restoreButton);

    await waitFor(() =>
      expect(restoreVersion).toHaveBeenCalledWith('p1', 'Notes/Draft.md', 'snap-checkpoint'),
    );
    await waitFor(() =>
      expect(useDocumentStore.getState().rawContent).toBe('Restored snapshot body'),
    );
    expect(useDocumentStore.getState().savedSha256).toBe('sha-restored');
  });
});

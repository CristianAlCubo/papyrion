import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { RecoveryEntry } from '@papyrion/shared';
import { RecoveryModal } from './RecoveryModal';
import { useRecoveryStore } from '../../stores/useRecoveryStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

function makeEntry(overrides: Partial<RecoveryEntry> = {}): RecoveryEntry {
  return {
    id: 'entry-1',
    projectId: 'p1',
    docPath: 'Notes/Architecture.md',
    reason: 'unsaved_journal',
    recoveredSha256: 'rec-sha',
    diskSha256: 'disk-sha',
    updatedAt: '2026-01-02T03:04:05Z',
    recoveredContent: '---\ntitle: Arch\n---\n\nRecovered paragraph text\n',
    diskContent: '---\ntitle: Arch\n---\n\nDisk paragraph text\n',
    corrupted: false,
    ...overrides,
  };
}

function seedModal(entries: RecoveryEntry[]) {
  useRecoveryStore.setState({
    projectId: 'p1',
    entries,
    modalOpen: true,
    loading: false,
    error: null,
  });
}

describe('RecoveryModal', () => {
  beforeEach(() => {
    useRecoveryStore.getState().reset();
    useDocumentStore.getState().reset();
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    useRecoveryStore.getState().reset();
    useDocumentStore.getState().reset();
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  it('displays reason, timestamps and a line diff between disk and recovered content', () => {
    seedModal([makeEntry()]);
    render(<RecoveryModal />);

    expect(screen.getByText('Notes/Architecture.md')).toBeInTheDocument();
    expect(screen.getByText('Unsaved Session')).toBeInTheDocument();
    expect(screen.getByText('Disk Version')).toBeInTheDocument();
    expect(screen.getByText('Recovered Version')).toBeInTheDocument();
    expect(screen.getByText('Disk paragraph text')).toBeInTheDocument();
    expect(screen.getByText('Recovered paragraph text')).toBeInTheDocument();
    expect(screen.getByTestId('diff-viewer')).toBeInTheDocument();
    expect(screen.getByText('Restore Recovered Version')).toBeInTheDocument();
    expect(screen.getByText('Keep Disk Version')).toBeInTheDocument();
    expect(screen.getByText('Save Recovered as Copy')).toBeInTheDocument();
  });

  it('shows Interrupted Write reason for temp-file recovery entries', () => {
    seedModal([makeEntry({ reason: 'interrupted_write' })]);
    render(<RecoveryModal />);
    expect(screen.getByText('Interrupted Write')).toBeInTheDocument();
  });

  it('triggers resolve_recovery for all three non-destructive resolutions', async () => {
    const resolveRecovery = vi.fn(async () => ({ resolvedPath: 'Notes/Architecture.md' }));
    setTransport(createMockTransport({ resolveRecovery }));

    const entry = makeEntry();
    seedModal([entry]);
    const { unmount } = render(<RecoveryModal />);
    fireEvent.click(screen.getByRole('button', { name: /Restore Recovered Version/i }));
    await waitFor(() =>
      expect(resolveRecovery).toHaveBeenCalledWith('p1', entry.id, 'restore_recovered'),
    );
    expect(useRecoveryStore.getState().entries).toHaveLength(0);
    unmount();

    resolveRecovery.mockClear();
    seedModal([entry]);
    const second = render(<RecoveryModal />);
    fireEvent.click(screen.getByRole('button', { name: /Keep Disk Version/i }));
    await waitFor(() =>
      expect(resolveRecovery).toHaveBeenCalledWith('p1', entry.id, 'keep_disk'),
    );
    second.unmount();

    resolveRecovery.mockClear();
    seedModal([entry]);
    render(<RecoveryModal />);
    fireEvent.click(screen.getByRole('button', { name: /Save Recovered as Copy/i }));
    await waitFor(() =>
      expect(resolveRecovery).toHaveBeenCalledWith('p1', entry.id, 'save_as_copy'),
    );
  });

  it('keeps entries accessible when dismissed without resolving', () => {
    seedModal([makeEntry()]);
    const { unmount } = render(<RecoveryModal />);
    fireEvent.click(screen.getByText('Decide Later'));
    expect(useRecoveryStore.getState().modalOpen).toBe(false);
    expect(useRecoveryStore.getState().entries).toHaveLength(1);
    unmount();
  });
});

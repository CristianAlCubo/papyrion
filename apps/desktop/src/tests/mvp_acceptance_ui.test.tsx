import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type {
  DocumentMetadata,
  DocumentPayload,
  FrontmatterPatch,
  FrontmatterValue,
  RecoveryEntry,
  SaveDocumentResult,
  VersionSnapshot,
} from '@papyrion/shared';
import { useDocumentStore } from '../stores/useDocumentStore';
import { useRecoveryStore } from '../stores/useRecoveryStore';
import { resetTransport, setTransport } from '../lib/transport';
import { createMockTransport } from '../test/mockTransport';
import { renderMarkdownToHtml } from '../lib/markdownRender';
import { RecoveryModal } from '../features/recovery/RecoveryModal';
import { VersionHistoryDrawer } from '../features/versions/VersionHistoryDrawer';
import { PropertiesPanel } from '../features/properties/PropertiesPanel';

function makePayload(
  path: string,
  rawContent: string,
  sha256 = 'sha-1',
  metadata?: DocumentMetadata,
): DocumentPayload {
  const fmEnd = rawContent.startsWith('---\n') ? rawContent.indexOf('\n---', 4) : -1;
  const bodyContent =
    fmEnd >= 0 ? rawContent.slice(rawContent.indexOf('\n', fmEnd + 1) + 1) : rawContent;
  return {
    projectId: 'p1',
    path,
    rawContent,
    bodyContent,
    metadata: metadata ?? { title: path, tags: [], customFields: [] },
    sha256,
    modifiedAt: '2026-01-01T00:00:00Z',
    sizeBytes: rawContent.length,
  };
}

function makeSaveResult(path: string, sha256 = 'sha-saved'): SaveDocumentResult {
  return {
    path,
    sha256,
    modifiedAt: '2026-01-01T00:00:01Z',
    sizeBytes: 100,
    autoSnapshotCreated: false,
  };
}

async function flushMicrotasks(times = 8): Promise<void> {
  for (let i = 0; i < times; i += 1) {
    await Promise.resolve();
  }
}

describe('MVP UI Acceptance Suite (AC-01..AC-10)', () => {
  beforeEach(() => {
    useDocumentStore.getState().reset();
    useRecoveryStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    cleanup();
    useDocumentStore.getState().reset();
    useRecoveryStore.getState().reset();
    vi.useRealTimers();
    resetTransport();
  });

  it('AC-01: edit -> debounced autosave -> close -> reopen preserves exact content', async () => {
    vi.useFakeTimers();
    let disk = makePayload('Notes/Chapter.md', '---\ntitle: Chapter\n---\n\nInitial body');
    let saveCount = 0;
    const writeDocument = vi.fn(
      async (_projectId: string, _path: string, content: string): Promise<SaveDocumentResult> => {
        saveCount += 1;
        disk = makePayload('Notes/Chapter.md', content, `sha-${saveCount + 1}`);
        return makeSaveResult('Notes/Chapter.md', disk.sha256);
      },
    );
    const clearRecoveryJournal = vi.fn(async () => undefined);
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => disk),
        writeDocument,
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal,
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/Chapter.md');
    const edited = '---\ntitle: Chapter\n---\n\nAutosaved paragraph without losses.';
    useDocumentStore.getState().updateContent(edited);
    expect(useDocumentStore.getState().saveStatus).toBe('unsaved');

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(writeDocument).toHaveBeenCalledWith('p1', 'Notes/Chapter.md', edited, 'sha-1');
    expect(useDocumentStore.getState().saveStatus).toBe('saved');
    expect(clearRecoveryJournal).toHaveBeenCalledWith('p1', 'Notes/Chapter.md');

    // Simulate closing and reopening the app.
    useDocumentStore.getState().reset();
    await useDocumentStore.getState().openDocument('p1', 'Notes/Chapter.md');
    expect(useDocumentStore.getState().rawContent).toBe(edited);
    expect(useDocumentStore.getState().saveStatus).toBe('saved');
  });

  it('AC-02: unsaved edit journal survives crash and is restored through Recovery UI', async () => {
    vi.useFakeTimers();
    const disk = makePayload('Notes/Crash.md', 'Recovered after crash');
    const journalWrites: Array<{ path: string; content: string }> = [];
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () =>
          makePayload('Notes/Crash.md', 'Saved on disk version'),
        ),
        writeDocument: vi.fn(async () => makeSaveResult('Notes/Crash.md')),
        writeRecoveryJournal: vi.fn(async (_p: string, path: string, content: string) => {
          journalWrites.push({ path, content });
        }),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/Crash.md');
    useDocumentStore.getState().updateContent('Recovered after crash');
    // Recovery journal heartbeat writes at 300ms, long before the 1000ms save.
    await vi.advanceTimersByTimeAsync(300);
    expect(journalWrites).toHaveLength(1);
    expect(journalWrites[0]?.content).toBe('Recovered after crash');

    // Simulated unexpected termination: reset in-memory store without saving.
    useDocumentStore.getState().reset();
    vi.useRealTimers();

    const entry: RecoveryEntry = {
      id: 'journal-hash',
      projectId: 'p1',
      docPath: 'Notes/Crash.md',
      reason: 'unsaved_journal',
      recoveredSha256: 'rec-sha',
      diskSha256: 'disk-sha',
      updatedAt: '2026-01-02T03:04:05Z',
      recoveredContent: 'Recovered after crash',
      diskContent: 'Saved on disk version',
      corrupted: false,
    };
    const resolveRecovery = vi.fn(async () => ({ resolvedPath: 'Notes/Crash.md' }));
    setTransport(
      createMockTransport({
        scanRecoveryEntries: vi.fn(async () => [entry]),
        resolveRecovery,
        readDocument: vi.fn(async () => disk),
      }),
    );

    await useRecoveryStore.getState().scan('p1');
    expect(useRecoveryStore.getState().modalOpen).toBe(true);
    render(<RecoveryModal />);
    expect(screen.getByText('Notes/Crash.md')).toBeInTheDocument();
    expect(screen.getByText('Recovered after crash')).toBeInTheDocument();
    expect(screen.getByText('Saved on disk version')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Restore Recovered Version/i }));
    await waitFor(() =>
      expect(resolveRecovery).toHaveBeenCalledWith('p1', 'journal-hash', 'restore_recovered'),
    );
    expect(useRecoveryStore.getState().entries).toHaveLength(0);
  });

  it('AC-03: inspect and non-destructively restore a version preserving current as Pre-Restore', async () => {
    const current = makePayload('Notes/History.md', 'Current version content', 'sha-current');
    const restored = makePayload('Notes/History.md', 'Older version content', 'sha-restored');
    const snapshots: VersionSnapshot[] = [
      {
        id: 'cp-1',
        docPath: 'Notes/History.md',
        kind: 'checkpoint',
        label: 'Release candidate',
        contentSha256: 'sha-old',
        byteSize: 20,
        createdAt: '2026-01-02T10:00:00Z',
      },
    ];
    let disk = current;
    const createCheckpoint = vi.fn(async (_p: string, _path: string, label?: string) => {
      const snap: VersionSnapshot = {
        id: 'cp-2',
        docPath: 'Notes/History.md',
        kind: 'checkpoint',
        label,
        contentSha256: 'sha-new',
        byteSize: 21,
        createdAt: '2026-01-03T10:00:00Z',
      };
      snapshots.push(snap);
      return snap;
    });
    const listVersions = vi.fn(async () => [...snapshots]);
    const readVersionContent = vi.fn(async (_p: string, _path: string, id: string) => {
      const snapshot = snapshots.find((s) => s.id === id) ?? snapshots[0]!;
      return { snapshot, content: 'Older version content' };
    });
    const restoreVersion = vi.fn(async () => {
      disk = restored;
      snapshots.push({
        id: 'pre-1',
        docPath: 'Notes/History.md',
        kind: 'pre_restore',
        label: 'Auto-saved before restore',
        contentSha256: 'sha-current',
        byteSize: 22,
        createdAt: '2026-01-04T10:00:00Z',
      });
      return restored;
    });
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => disk),
        writeDocument: vi.fn(async () => makeSaveResult('Notes/History.md', disk.sha256)),
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
        listVersions,
        readVersionContent,
        createCheckpoint,
        restoreVersion,
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/History.md');
    render(<VersionHistoryDrawer />);
    await waitFor(() => expect(screen.getByText('Checkpoint')).toBeInTheDocument());

    // Create an explicit checkpoint with label.
    fireEvent.click(screen.getByRole('button', { name: /Save Checkpoint/i }));
    const labelInput = await screen.findByLabelText('Checkpoint label');
    fireEvent.change(labelInput, { target: { value: 'Before rewrite' } });
    fireEvent.click(screen.getByRole('button', { name: /Create Checkpoint/i }));
    await waitFor(() =>
      expect(createCheckpoint).toHaveBeenCalledWith('p1', 'Notes/History.md', 'Before rewrite'),
    );

    // Inspect and restore the older checkpoint.
    const checkpointItem = await screen.findByText('Release candidate');
    fireEvent.click(checkpointItem);
    await waitFor(() =>
      expect(readVersionContent).toHaveBeenCalledWith('p1', 'Notes/History.md', 'cp-1'),
    );
    const restoreBtn = await screen.findByRole('button', { name: /Restore This Version/i });
    expect(
      screen.getByText(
        'Your current document will be saved as a Pre-Restore backup before restoring.',
      ),
    ).toBeInTheDocument();
    fireEvent.click(restoreBtn);
    await waitFor(() =>
      expect(restoreVersion).toHaveBeenCalledWith('p1', 'Notes/History.md', 'cp-1'),
    );
    await waitFor(() =>
      expect(useDocumentStore.getState().rawContent).toBe('Older version content'),
    );
    // Pre-Restore backup appears in history (non-destructive restore).
    await waitFor(() => expect(screen.getAllByText('Pre-Restore Backup').length).toBeGreaterThan(0));
  });

  it('AC-04: editing YAML metadata via PropertiesPanel preserves unknown properties', async () => {
    const metadata: DocumentMetadata = {
      title: 'Old Title',
      status: 'draft',
      tags: ['existing'],
      customFields: [
        ['author', 'Ada Lovelace'],
        ['custom_score', 42],
        ['publish', false],
      ],
    };
    const payload = makePayload(
      'Notes/Meta.md',
      '---\ntitle: Old Title\nstatus: draft\ntags:\n  - existing\nauthor: Ada Lovelace\ncustom_score: 42\npublish: false\n---\n\nBody',
      'sha-1',
      metadata,
    );
    const patchDocumentFrontmatter = vi.fn(
      async (rawContent: string, patch: FrontmatterPatch) => {
        // Minimal patch simulation: only modifies listed keys; unknown fields stay intact.
        const nextMetadata: DocumentMetadata = {
          ...metadata,
          tags: [...metadata.tags],
          customFields: metadata.customFields.map(([k, v]) => [k, v] as [string, FrontmatterValue]),
        };
        for (const [key, value] of patch.set) {
          if (key === 'title') nextMetadata.title = String(value);
          else if (key === 'tags' && Array.isArray(value)) {
            nextMetadata.tags = value.map((item) => String(item));
          }
        }
        return {
          rawContent: rawContent,
          bodyContent: payload.bodyContent,
          metadata: nextMetadata,
        };
      },
    );
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => payload),
        patchDocumentFrontmatter,
        listMetadataFacets: vi.fn(async () => ({
          tags: ['existing', 'new-tag'],
          statuses: ['draft', 'review'],
          customKeys: ['author', 'custom_score', 'publish'],
        })),
        writeDocument: vi.fn(async () => makeSaveResult('Notes/Meta.md')),
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/Meta.md');
    render(<PropertiesPanel />);
    expect(screen.getByLabelText('Title')).toHaveValue('Old Title');
    expect(screen.getByText('author')).toBeInTheDocument();
    expect(screen.getByText('custom_score')).toBeInTheDocument();
    expect(screen.getByDisplayValue('42')).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'New Title' } });
    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(1));
    const [, patch] = patchDocumentFrontmatter.mock.calls[0] as [string, FrontmatterPatch];
    expect(patch.set).toEqual([['title', 'New Title']]);
    expect(patch.remove).toEqual([]);

    await waitFor(() =>
      expect(useDocumentStore.getState().metadata.title).toBe('New Title'),
    );
    const after = useDocumentStore.getState().metadata;
    expect(after.customFields).toEqual(
      expect.arrayContaining([
        ['author', 'Ada Lovelace'],
        ['custom_score', 42],
        ['publish', false],
      ]),
    );
  });

  it('AC-07: Reading and Editing modes display the same underlying content correctly', async () => {
    const raw = [
      '---',
      'title: Shared Content',
      '---',
      '',
      '# Editorial Heading',
      '',
      '| Col A | Col B |',
      '| --- | --- |',
      '| 1 | 2 |',
      '',
      'Inline math $E = mc^2$ and block math:',
      '',
      '$$',
      '\\int_0^1 x^2 dx',
      '$$',
      '',
      '```ts',
      'const answer = 42;',
      '```',
      '',
      'Link to [[Other Note|Other]].',
      '',
    ].join('\n');
    const payload = makePayload('Notes/Shared.md', raw, 'sha-shared', {
      title: 'Shared Content',
      tags: [],
      customFields: [],
    });
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => payload),
        writeDocument: vi.fn(async () => makeSaveResult('Notes/Shared.md')),
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/Shared.md');
    const state = useDocumentStore.getState();
    // Editor buffer has full raw content including YAML frontmatter.
    expect(state.rawContent).toBe(raw);
    // Reading body is derived from the exact same document state.
    expect(state.bodyContent).toContain('# Editorial Heading');

    const html = await renderMarkdownToHtml(useDocumentStore.getState().bodyContent);
    expect(html).toContain('Editorial Heading');
    expect(html).toContain('<table');
    expect(html).toContain('katex');
    expect(html).toContain('shiki');
    expect(html).toContain('answer');
    expect(html).toContain('papyrion-wikilink');
    // YAML frontmatter is never rendered into the reading body.
    expect(html).not.toContain('title: Shared Content');

    // Mode switches never replace the single source of truth content.
    useDocumentStore.getState().setViewMode('read');
    expect(useDocumentStore.getState().bodyContent).toBe(state.bodyContent);
    useDocumentStore.getState().setViewMode('split');
    expect(useDocumentStore.getState().rawContent).toBe(raw);
    useDocumentStore.getState().setViewMode('edit');
    expect(useDocumentStore.getState().rawContent).toBe(raw);
  });

  it('AC-08: switching edit -> read -> split -> edit preserves pending changes and autosave finishes', async () => {
    vi.useFakeTimers();
    const doc = makePayload('Notes/Modes.md', 'initial content', 'sha-initial');
    const writeDocument = vi.fn(async () => makeSaveResult('Notes/Modes.md', 'sha-saved'));
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => doc),
        writeDocument,
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/Modes.md');
    useDocumentStore.getState().updateContent('pending edit across modes');
    expect(useDocumentStore.getState().saveStatus).toBe('unsaved');

    await vi.advanceTimersByTimeAsync(400);
    useDocumentStore.getState().setViewMode('read');
    useDocumentStore.getState().setViewMode('split');
    useDocumentStore.getState().setViewMode('edit');

    const pending = useDocumentStore.getState();
    expect(pending.rawContent).toBe('pending edit across modes');
    expect(pending.saveStatus).toBe('unsaved');
    expect(writeDocument).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(600);
    await flushMicrotasks();
    expect(writeDocument).toHaveBeenCalledWith(
      'p1',
      'Notes/Modes.md',
      'pending edit across modes',
      'sha-initial',
    );
    expect(useDocumentStore.getState().saveStatus).toBe('saved');
    expect(useDocumentStore.getState().savedContent).toBe('pending edit across modes');
  });

  it('AC-10: failed save never overwrites user data silently; keeps buffer/journal and retry succeeds', async () => {
    vi.useFakeTimers();
    const disk = makePayload('Notes/Safe.md', 'previous valid content', 'sha-prev');
    let shouldFail = true;
    const writeDocument = vi.fn(async () => {
      if (shouldFail) {
        throw new Error('simulated disk failure');
      }
      return makeSaveResult('Notes/Safe.md', 'sha-retried');
    });
    const writeRecoveryJournal = vi.fn(async () => undefined);
    const clearRecoveryJournal = vi.fn(async () => undefined);
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => disk),
        writeDocument,
        writeRecoveryJournal,
        clearRecoveryJournal,
      }),
    );

    await useDocumentStore.getState().openDocument('p1', 'Notes/Safe.md');
    const edited = 'unsaved user content that must not be lost';
    useDocumentStore.getState().updateContent(edited);
    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();

    const failed = useDocumentStore.getState();
    expect(failed.saveStatus).toBe('error');
    expect(failed.lastError).toContain('simulated disk failure');
    // Buffer and saved content remain intact; recovery journal is NOT cleared.
    expect(failed.rawContent).toBe(edited);
    expect(failed.savedContent).toBe('previous valid content');
    expect(clearRecoveryJournal).not.toHaveBeenCalled();
    // Journal heartbeat keeps protecting unsaved work while in error state.
    await vi.advanceTimersByTimeAsync(2000);
    expect(writeRecoveryJournal).toHaveBeenCalledWith('p1', 'Notes/Safe.md', edited, 'sha-prev');

    // Retry once disk writes succeed again.
    shouldFail = false;
    await useDocumentStore.getState().retrySave();
    await flushMicrotasks();
    const recovered = useDocumentStore.getState();
    expect(recovered.saveStatus).toBe('saved');
    expect(recovered.rawContent).toBe(edited);
    expect(recovered.savedContent).toBe(edited);
    expect(recovered.savedSha256).toBe('sha-retried');
    expect(clearRecoveryJournal).toHaveBeenCalledWith('p1', 'Notes/Safe.md');
  });
});

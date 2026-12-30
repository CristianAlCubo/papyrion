import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocumentPayload, SaveDocumentResult } from '@papyrion/shared';
import { useDocumentStore } from './useDocumentStore';
import { resetTransport, setTransport } from '../lib/transport';
import { createMockTransport } from '../test/mockTransport';

function makeDoc(path: string, rawContent: string, sha256 = 'sha-initial'): DocumentPayload {
  return {
    projectId: 'p1',
    path,
    rawContent,
    bodyContent: rawContent.includes('---\n') ? rawContent.slice(rawContent.indexOf('---', 4) + 4) : rawContent,
    metadata: { title: path, tags: [], customFields: [] },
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
    sizeBytes: 42,
    autoSnapshotCreated: false,
  };
}

async function flushMicrotasks(times = 6): Promise<void> {
  for (let i = 0; i < times; i += 1) {
    await Promise.resolve();
  }
}

describe('useDocumentStore autosave & single source of truth', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    useDocumentStore.getState().reset();
    vi.useRealTimers();
  });

  it('edit -> unsaved -> 1000ms debounce saves -> saving -> saved and clears recovery journal (AC-01)', async () => {
    const doc = makeDoc('Notes/A.md', '---\ntitle: A\n---\n\nold body');
    const readDocument = vi.fn(async () => doc);
    const writeDocument = vi.fn(async () => makeSaveResult(doc.path, 'sha-new'));
    const writeRecoveryJournal = vi.fn(async () => undefined);
    const clearRecoveryJournal = vi.fn(async () => undefined);
    setTransport(
      createMockTransport({
        readDocument,
        writeDocument,
        writeRecoveryJournal,
        clearRecoveryJournal,
      }),
    );

    const opened = await useDocumentStore.getState().openDocument('p1', doc.path);
    expect(opened).toBe(true);
    expect(useDocumentStore.getState().saveStatus).toBe('saved');

    const edited = '---\ntitle: A\n---\n\nnew body';
    useDocumentStore.getState().updateContent(edited);
    expect(useDocumentStore.getState().saveStatus).toBe('unsaved');
    expect(useDocumentStore.getState().rawContent).toBe(edited);

    // Journal heartbeat writes 300ms after edit begins, without writing to disk yet.
    await vi.advanceTimersByTimeAsync(300);
    expect(writeRecoveryJournal).toHaveBeenCalledWith('p1', doc.path, edited, 'sha-initial');
    expect(writeDocument).not.toHaveBeenCalled();

    // Just before debounce expiry no save yet.
    await vi.advanceTimersByTimeAsync(699);
    expect(writeDocument).not.toHaveBeenCalled();

    // At 1000ms the save starts immediately in "saving" state.
    vi.advanceTimersByTime(1);
    expect(useDocumentStore.getState().saveStatus).toBe('saving');
    expect(writeDocument).toHaveBeenCalledTimes(1);
    expect(writeDocument).toHaveBeenCalledWith('p1', doc.path, edited, 'sha-initial');

    await flushMicrotasks();
    const state = useDocumentStore.getState();
    expect(state.saveStatus).toBe('saved');
    expect(state.savedContent).toBe(edited);
    expect(state.savedSha256).toBe('sha-new');
    expect(state.lastError).toBeNull();
    expect(clearRecoveryJournal).toHaveBeenCalledWith('p1', doc.path);
  });

  it('preserves pending edits and autosave across edit -> read -> split -> edit mode switches (AC-07, AC-08)', async () => {
    const doc = makeDoc('Notes/B.md', 'original');
    const writeDocument = vi.fn(async () => makeSaveResult(doc.path));
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => doc),
        writeDocument,
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', doc.path);
    const edited = 'edited while in split';
    useDocumentStore.getState().updateContent(edited);
    expect(useDocumentStore.getState().saveStatus).toBe('unsaved');

    await vi.advanceTimersByTimeAsync(500);
    useDocumentStore.getState().setViewMode('read');
    useDocumentStore.getState().setViewMode('split');
    useDocumentStore.getState().setViewMode('edit');

    const mid = useDocumentStore.getState();
    expect(mid.rawContent).toBe(edited);
    expect(mid.saveStatus).toBe('unsaved');
    expect(mid.viewMode).toBe('edit');
    expect(writeDocument).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(500);
    await flushMicrotasks();
    const finalState = useDocumentStore.getState();
    expect(writeDocument).toHaveBeenCalledTimes(1);
    expect(writeDocument).toHaveBeenCalledWith('p1', doc.path, edited, 'sha-initial');
    expect(finalState.saveStatus).toBe('saved');
    expect(finalState.savedContent).toBe(edited);
  });

  it('flushes the old note to disk before opening another note (AC-01)', async () => {
    const docA = makeDoc('Notes/A.md', 'alpha');
    const docB = makeDoc('Notes/B.md', 'beta', 'sha-b');
    const callOrder: string[] = [];
    const readDocument = vi.fn(async (_projectId: string, path: string) => {
      callOrder.push(`read:${path}`);
      return path === docA.path ? docA : docB;
    });
    const writeDocument = vi.fn(async (_projectId: string, path: string, content: string) => {
      callOrder.push(`write:${path}:${content}`);
      return makeSaveResult(path, 'sha-a-saved');
    });
    setTransport(
      createMockTransport({
        readDocument,
        writeDocument,
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', docA.path);
    useDocumentStore.getState().updateContent('alpha pending edits');
    expect(useDocumentStore.getState().saveStatus).toBe('unsaved');

    // Navigate before debounce fires.
    await useDocumentStore.getState().openDocument('p1', docB.path);

    const writeIndex = callOrder.findIndex((entry) => entry.startsWith(`write:${docA.path}`));
    const readBIndex = callOrder.indexOf(`read:${docB.path}`);
    expect(writeIndex).toBeGreaterThanOrEqual(0);
    expect(readBIndex).toBeGreaterThan(writeIndex);
    expect(writeDocument).toHaveBeenCalledWith(
      'p1',
      docA.path,
      'alpha pending edits',
      'sha-initial',
    );

    const state = useDocumentStore.getState();
    expect(state.path).toBe(docB.path);
    expect(state.rawContent).toBe('beta');
    expect(state.saveStatus).toBe('saved');
  });

  it('on write failure enters error, keeps buffer and recovery journal, and Retry succeeds (AC-10)', async () => {
    const doc = makeDoc('Notes/C.md', 'initial');
    const writeDocument = vi
      .fn()
      .mockRejectedValueOnce(new Error('disk full'))
      .mockResolvedValueOnce(makeSaveResult(doc.path, 'sha-recovered'));
    const writeRecoveryJournal = vi.fn(async () => undefined);
    const clearRecoveryJournal = vi.fn(async () => undefined);
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => doc),
        writeDocument,
        writeRecoveryJournal,
        clearRecoveryJournal,
      }),
    );

    await useDocumentStore.getState().openDocument('p1', doc.path);
    useDocumentStore.getState().updateContent('precious unsaved text');
    vi.advanceTimersByTime(1000);
    await flushMicrotasks(10);

    const failed = useDocumentStore.getState();
    expect(failed.saveStatus).toBe('error');
    expect(failed.lastError).toContain('disk full');
    expect(failed.rawContent).toBe('precious unsaved text');
    expect(failed.savedContent).toBe('initial');
    expect(clearRecoveryJournal).not.toHaveBeenCalled();
    expect(writeRecoveryJournal).toHaveBeenCalledWith(
      'p1',
      doc.path,
      'precious unsaved text',
      'sha-initial',
    );

    const ok = await useDocumentStore.getState().retrySave();
    expect(ok).toBe(true);
    const recovered = useDocumentStore.getState();
    expect(recovered.saveStatus).toBe('saved');
    expect(recovered.savedSha256).toBe('sha-recovered');
    expect(recovered.savedContent).toBe('precious unsaved text');
    expect(writeDocument).toHaveBeenCalledTimes(2);
    expect(clearRecoveryJournal).toHaveBeenCalledWith('p1', doc.path);
  });

  it('applyFrontmatterPatch updates raw/body/metadata and marks the document dirty', async () => {
    const doc = makeDoc('Notes/D.md', '---\ntitle: Old\n---\n\nbody');
    const patched = {
      rawContent: '---\ntitle: New\n---\n\nbody',
      bodyContent: '\nbody',
      metadata: { title: 'New', tags: ['x'], customFields: [] },
    };
    const patchDocumentFrontmatter = vi.fn(async () => patched);
    const writeDocument = vi.fn(async () => makeSaveResult(doc.path, 'sha-patched'));
    setTransport(
      createMockTransport({
        readDocument: vi.fn(async () => doc),
        patchDocumentFrontmatter,
        writeDocument,
        writeRecoveryJournal: vi.fn(async () => undefined),
        clearRecoveryJournal: vi.fn(async () => undefined),
      }),
    );

    await useDocumentStore.getState().openDocument('p1', doc.path);
    const ok = await useDocumentStore
      .getState()
      .applyFrontmatterPatch({ set: [['title', 'New']], remove: [] });
    expect(ok).toBe(true);
    const state = useDocumentStore.getState();
    expect(state.saveStatus).toBe('unsaved');
    expect(state.rawContent).toBe(patched.rawContent);
    expect(state.bodyContent).toBe(patched.bodyContent);
    expect(state.metadata.title).toBe('New');

    await vi.advanceTimersByTimeAsync(1000);
    await flushMicrotasks();
    expect(writeDocument).toHaveBeenCalledWith('p1', doc.path, patched.rawContent, 'sha-initial');
    expect(useDocumentStore.getState().saveStatus).toBe('saved');
  });
});

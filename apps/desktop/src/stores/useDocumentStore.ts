import { create } from 'zustand';
import {
  autosaveReducer,
  initialState as initialAutosaveState,
} from '@papyrion/shared';
import type {
  AutosaveEvent,
  AutosaveState,
  DocumentMetadata,
  DocumentPayload,
  FrontmatterPatch,
  SaveStatus,
} from '@papyrion/shared';
import { errorMessage, getTransport } from '../lib/transport';
import { extractBodyContent } from '../lib/frontmatter';

export type ViewMode = 'edit' | 'read' | 'split';

export interface EditorSelection {
  anchor: number;
  head: number;
  scrollTop: number;
}

export const AUTOSAVE_DEBOUNCE_MS = 1000;
export const AUTOSAVE_MAX_WAIT_MS = 5000;
export const RECOVERY_INITIAL_DELAY_MS = 300;
export const RECOVERY_HEARTBEAT_INTERVAL_MS = 2000;

const EMPTY_METADATA: DocumentMetadata = { tags: [], customFields: [] };

type TimerHandle = ReturnType<typeof setTimeout>;
type IntervalHandle = ReturnType<typeof setInterval>;

// Module-level timer & in-flight handles. `reset()` and `openDocument()` clear
// and invalidate them so tests and document switches stay deterministic.
let debounceTimer: TimerHandle | null = null;
let maxWaitTimer: TimerHandle | null = null;
let journalInitialTimer: TimerHandle | null = null;
let journalInterval: IntervalHandle | null = null;
let inFlightSave: Promise<boolean> | null = null;
let docGeneration = 0;

export interface DocumentStoreState {
  activeDocument: DocumentPayload | null;
  projectId: string | null;
  path: string | null;
  rawContent: string;
  bodyContent: string;
  metadata: DocumentMetadata;
  savedContent: string;
  savedSha256: string;
  saveStatus: SaveStatus;
  lastError: string | null;
  loadError: string | null;
  autosaveState: AutosaveState;
  viewMode: ViewMode;
  editorSelection: EditorSelection;
  dirtySince: number | null;
  loading: boolean;

  openDocument: (projectId: string, path: string) => Promise<boolean>;
  /** Loads an already-fetched payload (e.g. after restore_version) as the active document. */
  loadDocumentPayload: (payload: DocumentPayload, projectId?: string | null) => void;
  updateContent: (newRawContent: string) => void;
  applyFrontmatterPatch: (patch: FrontmatterPatch) => Promise<boolean>;
  saveNow: () => Promise<boolean>;
  flushActiveDocument: () => Promise<boolean>;
  retrySave: () => Promise<boolean>;
  setViewMode: (mode: ViewMode) => void;
  reloadFromDisk: () => Promise<boolean>;
  setEditorSelection: (selection: Partial<EditorSelection>) => void;
  clearLoadError: () => void;
  reset: () => void;
}

const baseState = {
  activeDocument: null as DocumentPayload | null,
  projectId: null as string | null,
  path: null as string | null,
  rawContent: '',
  bodyContent: '',
  metadata: EMPTY_METADATA,
  savedContent: '',
  savedSha256: '',
  saveStatus: 'saved' as SaveStatus,
  lastError: null as string | null,
  loadError: null as string | null,
  autosaveState: initialAutosaveState,
  viewMode: 'edit' as ViewMode,
  editorSelection: { anchor: 0, head: 0, scrollTop: 0 } as EditorSelection,
  dirtySince: null as number | null,
  loading: false,
};

export const useDocumentStore = create<DocumentStoreState>((set, get) => {
  const clearSaveTimers = () => {
    if (debounceTimer) {
      clearTimeout(debounceTimer);
      debounceTimer = null;
    }
    if (maxWaitTimer) {
      clearTimeout(maxWaitTimer);
      maxWaitTimer = null;
    }
  };

  const stopRecoveryHeartbeat = () => {
    if (journalInitialTimer) {
      clearTimeout(journalInitialTimer);
      journalInitialTimer = null;
    }
    if (journalInterval) {
      clearInterval(journalInterval);
      journalInterval = null;
    }
  };

  const applyEvent = (event: AutosaveEvent): AutosaveState => {
    const next = autosaveReducer(get().autosaveState, event);
    set({ autosaveState: next, saveStatus: next.status, lastError: next.lastError });
    return next;
  };

  const writeJournalNow = async (): Promise<void> => {
    const s = get();
    if (!s.projectId || !s.path || !s.activeDocument) return;
    if (s.saveStatus === 'saved') return;
    const projectId = s.projectId;
    const path = s.path;
    const content = s.rawContent;
    const baseSha = s.savedSha256 || undefined;
    try {
      await getTransport().writeRecoveryJournal(projectId, path, content, baseSha);
    } catch {
      // Journal writes are best-effort here; the close-flush path re-checks.
    }
  };

  const startRecoveryHeartbeat = () => {
    if (journalInitialTimer || journalInterval) return;
    journalInitialTimer = setTimeout(() => {
      journalInitialTimer = null;
      const current = get();
      if (!current.activeDocument || current.saveStatus === 'saved') return;
      void writeJournalNow();
      if (journalInterval === null) {
        journalInterval = setInterval(() => {
          const latest = get();
          if (!latest.activeDocument) return;
          if (latest.saveStatus === 'saved') return;
          void writeJournalNow();
        }, RECOVERY_HEARTBEAT_INTERVAL_MS);
      }
    }, RECOVERY_INITIAL_DELAY_MS);
  };

  const scheduleDebounce = () => {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      debounceTimer = null;
      void persistCurrent();
    }, AUTOSAVE_DEBOUNCE_MS);
  };

  const scheduleMaxWait = () => {
    if (maxWaitTimer) return;
    maxWaitTimer = setTimeout(() => {
      maxWaitTimer = null;
      void persistCurrent();
    }, AUTOSAVE_MAX_WAIT_MS);
  };

  const scheduleAutosave = () => {
    scheduleDebounce();
    scheduleMaxWait();
  };

  const persistCurrent = async (): Promise<boolean> => {
    const snapshot = get();
    const projectId = snapshot.projectId;
    const path = snapshot.path;
    if (!snapshot.activeDocument || !projectId || !path) return true;
    if (snapshot.saveStatus === 'saved' && snapshot.rawContent === snapshot.savedContent) {
      clearSaveTimers();
      return true;
    }

    // If a save is already in flight, wait for it and then save any edits that
    // arrived while it was running.
    if (inFlightSave) {
      const previous = inFlightSave;
      await previous.catch(() => false);
      const after = get();
      if (after.projectId !== projectId || after.path !== path) return true;
      if (after.saveStatus === 'saved' && after.rawContent === after.savedContent) return true;
      if (after.rawContent !== after.savedContent || after.saveStatus === 'error') {
        return persistCurrent();
      }
      return after.saveStatus === 'saved';
    }

    clearSaveTimers();
    const contentToSave = snapshot.rawContent;
    const expectedSha = snapshot.savedSha256 || undefined;
    const generationAtStart = docGeneration;

    if (snapshot.saveStatus !== 'saving') {
      applyEvent({ type: 'SAVE_STARTED' });
    }

    const run = (async (): Promise<boolean> => {
      try {
        const result = await getTransport().writeDocument(
          projectId,
          path,
          contentToSave,
          expectedSha,
        );

        if (generationAtStart !== docGeneration) {
          return true;
        }

        const latest = get();
        const nextAutosave = applyEvent({ type: 'SAVE_SUCCEEDED' });
        const editedDuringSave =
          nextAutosave.status === 'unsaved' || latest.rawContent !== contentToSave;

        set({
          savedContent: contentToSave,
          savedSha256: result.sha256,
          activeDocument: latest.activeDocument
            ? {
                ...latest.activeDocument,
                sha256: result.sha256,
                modifiedAt: result.modifiedAt,
                sizeBytes: result.sizeBytes,
              }
            : null,
        });

        if (editedDuringSave) {
          // Remain unsaved and schedule the next debounced write.
          scheduleAutosave();
          startRecoveryHeartbeat();
        } else {
          set({ dirtySince: null });
          stopRecoveryHeartbeat();
          try {
            await getTransport().clearRecoveryJournal(projectId, path);
          } catch {
            // A failed journal cleanup must not turn a successful save into an error.
          }
        }
        return true;
      } catch (error) {
        if (generationAtStart !== docGeneration) return false;
        applyEvent({ type: 'SAVE_FAILED', error: errorMessage(error) });
        // Keep the recovery journal content fresh for crash safety.
        await writeJournalNow();
        return false;
      }
    })();

    inFlightSave = run;
    try {
      return await run;
    } finally {
      if (inFlightSave === run) inFlightSave = null;
    }
  };

  const loadFromPayload = (payload: DocumentPayload, projectId: string, requestedPath: string) => {
    set({
      activeDocument: payload,
      projectId,
      path: payload.path || requestedPath,
      rawContent: payload.rawContent,
      bodyContent: payload.bodyContent,
      metadata: payload.metadata,
      savedContent: payload.rawContent,
      savedSha256: payload.sha256,
      saveStatus: 'saved',
      lastError: null,
      loadError: null,
      autosaveState: { ...initialAutosaveState },
      dirtySince: null,
      editorSelection: { anchor: 0, head: 0, scrollTop: 0 },
      loading: false,
    });
  };

  return {
    ...baseState,

    openDocument: async (projectId, path) => {
      // Always flush pending edits before switching documents.
      await get().flushActiveDocument();

      clearSaveTimers();
      stopRecoveryHeartbeat();
      docGeneration += 1;
      const generation = docGeneration;
      inFlightSave = null;
      set({ loading: true, loadError: null });

      try {
        const payload = await getTransport().readDocument(projectId, path);
        if (generation !== docGeneration) return false;
        loadFromPayload(payload, projectId, path);
        return true;
      } catch (error) {
        if (generation !== docGeneration) return false;
        set({ loading: false, loadError: errorMessage(error) });
        return false;
      }
    },

    loadDocumentPayload: (payload, projectId) => {
      clearSaveTimers();
      stopRecoveryHeartbeat();
      docGeneration += 1;
      inFlightSave = null;
      const resolvedProjectId = projectId ?? get().projectId ?? payload.projectId;
      loadFromPayload(payload, resolvedProjectId, payload.path);
    },

    updateContent: (newRawContent) => {
      const s = get();
      if (!s.activeDocument) return;
      if (s.rawContent === newRawContent) return;

      const nextBody = extractBodyContent(newRawContent);
      applyEvent({ type: 'EDIT' });
      set({
        rawContent: newRawContent,
        bodyContent: nextBody,
        dirtySince: s.dirtySince ?? Date.now(),
        activeDocument: {
          ...s.activeDocument,
          rawContent: newRawContent,
          bodyContent: nextBody,
        },
      });
      scheduleAutosave();
      startRecoveryHeartbeat();
    },

    applyFrontmatterPatch: async (patch) => {
      const s = get();
      if (!s.activeDocument || !s.path) return false;
      const generation = docGeneration;
      const rawAtRequest = s.rawContent;
      try {
        const result = await getTransport().patchDocumentFrontmatter(rawAtRequest, patch);
        if (generation !== docGeneration) return false;
        const current = get();
        if (!current.activeDocument) return false;

        const wasDirty = current.dirtySince;
        applyEvent({ type: 'EDIT' });
        set({
          rawContent: result.rawContent,
          bodyContent: result.bodyContent,
          metadata: result.metadata,
          dirtySince: wasDirty ?? Date.now(),
          activeDocument: {
            ...current.activeDocument,
            rawContent: result.rawContent,
            bodyContent: result.bodyContent,
            metadata: result.metadata,
          },
        });
        scheduleAutosave();
        startRecoveryHeartbeat();
        return true;
      } catch (error) {
        set({ lastError: errorMessage(error) });
        return false;
      }
    },

    saveNow: async () => {
      clearSaveTimers();
      return persistCurrent();
    },

    flushActiveDocument: async () => {
      const s = get();
      if (!s.activeDocument) return true;
      if (s.saveStatus === 'saved' && s.rawContent === s.savedContent) return true;
      clearSaveTimers();
      return persistCurrent();
    },

    retrySave: async () => {
      const s = get();
      if (!s.activeDocument) return false;
      if (s.saveStatus === 'error') {
        applyEvent({ type: 'RETRY' });
      }
      clearSaveTimers();
      return persistCurrent();
    },

    setViewMode: (mode) => {
      // Mode switching ONLY changes layout visibility. It never resets buffers,
      // selection, or pending autosave timers.
      set({ viewMode: mode });
    },

    reloadFromDisk: async () => {
      const s = get();
      if (!s.projectId || !s.path) return false;
      const projectId = s.projectId;
      const path = s.path;
      clearSaveTimers();
      stopRecoveryHeartbeat();
      docGeneration += 1;
      const generation = docGeneration;
      inFlightSave = null;
      set({ loading: true, loadError: null });
      try {
        const payload = await getTransport().readDocument(projectId, path);
        if (generation !== docGeneration) return false;
        loadFromPayload(payload, projectId, path);
        try {
          await getTransport().clearRecoveryJournal(projectId, path);
        } catch {
          // best-effort cleanup
        }
        return true;
      } catch (error) {
        if (generation !== docGeneration) return false;
        set({ loading: false, loadError: errorMessage(error) });
        return false;
      }
    },

    setEditorSelection: (selection) => {
      set({ editorSelection: { ...get().editorSelection, ...selection } });
    },

    clearLoadError: () => set({ loadError: null }),

    reset: () => {
      docGeneration += 1;
      inFlightSave = null;
      clearSaveTimers();
      stopRecoveryHeartbeat();
      set({
        ...baseState,
        metadata: EMPTY_METADATA,
        autosaveState: { ...initialAutosaveState },
        editorSelection: { anchor: 0, head: 0, scrollTop: 0 },
      });
    },
  };
});

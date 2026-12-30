import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AlertTriangle, Check, Loader2, X } from 'lucide-react';
import { Excalidraw, serializeAsJSON } from '@excalidraw/excalidraw';
import type { ExcalidrawElement } from '@excalidraw/excalidraw/types/element/types';
import type { AppState, BinaryFiles } from '@excalidraw/excalidraw/types/types';
import { saveStatusLabel } from '@papyrion/shared';
import type { SaveStatus } from '@papyrion/shared';
import { EmptyState, Button } from '@papyrion/ui';
import { errorMessage, getTransport } from '../../lib/transport';
import { baseName } from '../../lib/pathUtils';
import { usePreferencesStore } from '../../stores/usePreferencesStore';

const BOARD_AUTOSAVE_DEBOUNCE_MS = 1000;
const BOARD_JOURNAL_DEBOUNCE_MS = 300;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

interface ParsedBoard {
  elements: ExcalidrawElement[];
  appState: Partial<AppState>;
  originalAppState: Record<string, unknown>;
  files: BinaryFiles;
  preservedTop: Record<string, unknown>;
}

interface LoadedBoard {
  elements: ExcalidrawElement[];
  appState: Partial<AppState>;
  files: BinaryFiles;
}

function parseBoardJson(jsonContent: string): ParsedBoard | null {
  const parsed: unknown = JSON.parse(jsonContent);
  if (!isRecord(parsed)) return null;
  const elements = Array.isArray(parsed.elements)
    ? (parsed.elements as ExcalidrawElement[])
    : [];
  const rawAppState = isRecord(parsed.appState) ? parsed.appState : {};
  const files = isRecord(parsed.files) ? (parsed.files as unknown as BinaryFiles) : ({} as BinaryFiles);
  const preservedTop: Record<string, unknown> = { ...parsed };
  delete preservedTop.elements;
  delete preservedTop.appState;
  delete preservedTop.files;
  return {
    elements,
    appState: rawAppState as Partial<AppState>,
    originalAppState: rawAppState,
    files,
    preservedTop,
  };
}

export interface ExcalidrawViewProps {
  projectId: string;
  path: string;
  className?: string;
  onClose?: () => void;
  onSaved?: () => void;
}

export function ExcalidrawView({
  projectId,
  path,
  className,
  onClose,
  onSaved,
}: ExcalidrawViewProps) {
  const theme = usePreferencesStore((s) => s.settings.theme);

  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [board, setBoard] = useState<LoadedBoard | null>(null);
  const [boardNonce, setBoardNonce] = useState(0);
  const [status, setStatus] = useState<SaveStatus>('saved');
  const [lastError, setLastError] = useState<string | null>(null);

  const parsedRef = useRef<ParsedBoard | null>(null);
  const expectedShaRef = useRef('');
  const latestJsonRef = useRef('');
  const dirtyRef = useRef(false);
  const mountedRef = useRef(true);
  const savePromiseRef = useRef<Promise<boolean> | null>(null);
  const autosaveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const journalTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const onSavedRef = useRef(onSaved);
  const saveRef = useRef<(fromUnmount?: boolean) => Promise<boolean>>(async () => true);

  onSavedRef.current = onSaved;

  // Load the board JSON (preserving unknown top-level keys and appState extras).
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    void (async () => {
      try {
        const payload = await getTransport().readBoard(projectId, path);
        if (cancelled) return;
        const parsed = parseBoardJson(payload.jsonContent);
        if (!parsed) {
          setLoading(false);
          setLoadError('Board JSON must be an object');
          return;
        }
        parsedRef.current = parsed;
        expectedShaRef.current = payload.sha256;
        latestJsonRef.current = payload.jsonContent;
        dirtyRef.current = false;
        setBoard({
          elements: parsed.elements,
          appState: parsed.appState,
          files: parsed.files,
        });
        setBoardNonce((value) => value + 1);
        setStatus('saved');
        setLastError(null);
        setLoading(false);
      } catch (error) {
        if (cancelled) return;
        setLoading(false);
        setLoadError(errorMessage(error));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [projectId, path, loadAttempt]);

  const clearTimers = useCallback(() => {
    if (autosaveTimerRef.current) {
      clearTimeout(autosaveTimerRef.current);
      autosaveTimerRef.current = null;
    }
    if (journalTimerRef.current) {
      clearTimeout(journalTimerRef.current);
      journalTimerRef.current = null;
    }
  }, []);

  const saveNow = useCallback(async (): Promise<boolean> => {
    if (savePromiseRef.current) {
      await savePromiseRef.current.catch(() => false);
    }
    if (!dirtyRef.current) return true;
    const json = latestJsonRef.current;
    const expected = expectedShaRef.current || undefined;
    dirtyRef.current = false;
    if (mountedRef.current) setStatus('saving');

    const run = (async (): Promise<boolean> => {
      try {
        const result = await getTransport().writeBoard(projectId, path, json, expected);
        expectedShaRef.current = result.sha256;
        if (dirtyRef.current) {
          if (mountedRef.current) setStatus('unsaved');
        } else {
          if (mountedRef.current) {
            setStatus('saved');
            setLastError(null);
          }
          try {
            await getTransport().clearRecoveryJournal(projectId, path);
          } catch {
            // Journal cleanup is best effort after a successful save.
          }
        }
        onSavedRef.current?.();
        return true;
      } catch (error) {
        dirtyRef.current = true;
        if (mountedRef.current) {
          setStatus('error');
          setLastError(errorMessage(error));
        }
        return false;
      }
    })();

    savePromiseRef.current = run;
    const ok = await run;
    if (savePromiseRef.current === run) savePromiseRef.current = null;
    return ok;
  }, [projectId, path]);

  saveRef.current = saveNow;

  const scheduleSave = useCallback(() => {
    if (autosaveTimerRef.current) clearTimeout(autosaveTimerRef.current);
    autosaveTimerRef.current = setTimeout(() => {
      autosaveTimerRef.current = null;
      void saveRef.current();
    }, BOARD_AUTOSAVE_DEBOUNCE_MS);
  }, []);

  const scheduleJournal = useCallback(() => {
    if (journalTimerRef.current) clearTimeout(journalTimerRef.current);
    journalTimerRef.current = setTimeout(() => {
      journalTimerRef.current = null;
      void getTransport()
        .writeRecoveryJournal(
          projectId,
          path,
          latestJsonRef.current,
          expectedShaRef.current || undefined,
        )
        .catch(() => undefined);
    }, BOARD_JOURNAL_DEBOUNCE_MS);
  }, [projectId, path]);

  const handleChange = useCallback(
    (elements: readonly ExcalidrawElement[], appState: AppState, files: BinaryFiles) => {
      const parsed = parsedRef.current;
      if (!parsed) return;
      try {
        const serialized = JSON.parse(
          serializeAsJSON(elements, { ...appState, theme }, files, 'local'),
        ) as Record<string, unknown>;
        const serializedApp = isRecord(serialized.appState) ? serialized.appState : {};
        const mergedApp = { ...parsed.originalAppState, ...serializedApp, theme };
        const next: Record<string, unknown> = {
          ...parsed.preservedTop,
          ...serialized,
          type: parsed.preservedTop.type ?? serialized.type ?? 'excalidraw',
          version: parsed.preservedTop.version ?? serialized.version ?? 2,
          source: parsed.preservedTop.source ?? serialized.source ?? 'https://papyrion.app',
          elements: serialized.elements ?? elements,
          appState: mergedApp,
          files: serialized.files ?? files,
        };
        latestJsonRef.current = JSON.stringify(next, null, 2);
        dirtyRef.current = true;
        if (mountedRef.current) {
          setStatus('unsaved');
          setLastError(null);
        }
        scheduleJournal();
        scheduleSave();
      } catch {
        // Ignore transient serialization errors; next change will retry.
      }
    },
    [scheduleJournal, scheduleSave, theme],
  );

  // Flush on navigation / close / unmount.
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      clearTimers();
      if (dirtyRef.current) {
        void saveRef.current();
      }
    };
  }, [clearTimers]);

  const initialData = useMemo(() => {
    if (!board) return null;
    return {
      elements: board.elements,
      appState: { ...board.appState, theme },
      files: board.files,
    };
    // Only rebuild initialData when a new board document is loaded.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [board, boardNonce]);

  const statusClass =
    status === 'saved'
      ? 'pyr-autosave--saved'
      : status === 'unsaved'
        ? 'pyr-autosave--unsaved'
        : status === 'saving'
          ? 'pyr-autosave--saving'
          : 'pyr-autosave--error';

  return (
    <div className={`papyrion-board-view${className ? ` ${className}` : ''}`}>
      <div className="papyrion-board-view__bar">
        <span className="papyrion-board-view__title">{baseName(path)}</span>
        <div
          className={`pyr-autosave ${statusClass}`}
          data-status={status}
          role="status"
          aria-live="polite"
          title={lastError ?? undefined}
        >
          <span className="pyr-autosave__icon" aria-hidden="true">
            {status === 'saved' ? <Check size={13} strokeWidth={1.8} /> : null}
            {status === 'unsaved' ? <span className="pyr-autosave__dot" /> : null}
            {status === 'saving' ? (
              <Loader2 size={13} strokeWidth={1.8} className="pyr-spin" />
            ) : null}
            {status === 'error' ? <AlertTriangle size={13} strokeWidth={1.8} /> : null}
          </span>
          <span className="pyr-autosave__label">{saveStatusLabel(status)}</span>
          {status === 'error' ? (
            <button
              type="button"
              className="pyr-autosave__retry"
              onClick={() => {
                void saveNow();
              }}
            >
              Retry
            </button>
          ) : null}
        </div>
        {onClose ? (
          <button
            type="button"
            className="papyrion-icon-btn"
            aria-label="Close board editor"
            title="Close board editor"
            onClick={onClose}
          >
            <X size={16} strokeWidth={1.6} />
          </button>
        ) : null}
      </div>
      <div className="papyrion-board-view__canvas">
        {loading ? (
          <EmptyState title="Opening whiteboard…" description="Loading .excalidraw scene from disk." />
        ) : loadError ? (
          <EmptyState
            title="Could not open whiteboard"
            description={loadError}
            action={
              <Button variant="secondary" onClick={() => setLoadAttempt((n) => n + 1)}>
                Retry
              </Button>
            }
          />
        ) : board ? (
          <Excalidraw
            key={boardNonce}
            initialData={initialData}
            onChange={handleChange}
            theme={theme}
            UIOptions={{ canvasActions: { loadScene: false } }}
          />
        ) : null}
      </div>
    </div>
  );
}

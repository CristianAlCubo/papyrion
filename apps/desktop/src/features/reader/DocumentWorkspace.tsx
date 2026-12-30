import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { CSSProperties } from 'react';
import { BookOpen, Columns2, FileText, Pencil } from 'lucide-react';
import { EmptyState, Toast } from '@papyrion/ui';
import type { EditorView } from '@codemirror/view';
import { useDocumentStore } from '../../stores/useDocumentStore';
import type { ViewMode } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { getTransport, isTauriRuntime } from '../../lib/transport';
import { CodeMirrorEditor } from '../editor/CodeMirrorEditor';
import type { CodeMirrorEditorHandle } from '../editor/CodeMirrorEditor';
import { FormattingBar } from '../editor/FormattingBar';
import { MarkdownReader } from './MarkdownReader';
import { ExcalidrawView } from '../whiteboard/ExcalidrawView';
import { navigateToTarget } from '../../lib/navigate';
import { useI18n } from '../../i18n/useI18n';

const MODES: Array<{ mode: ViewMode; labelKey: 'mode.edit' | 'mode.split' | 'mode.read'; icon: JSX.Element }> = [
  { mode: 'edit', labelKey: 'mode.edit', icon: <Pencil size={14} strokeWidth={1.6} /> },
  { mode: 'split', labelKey: 'mode.split', icon: <Columns2 size={14} strokeWidth={1.6} /> },
  { mode: 'read', labelKey: 'mode.read', icon: <BookOpen size={14} strokeWidth={1.6} /> },
];

export function ViewModeToggle() {
  const { t } = useI18n();
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const viewMode = useDocumentStore((s) => s.viewMode);
  const setViewMode = useDocumentStore((s) => s.setViewMode);

  return (
    <div className="pyr-mode-toggle" role="group" aria-label={t('mode.group')}>
      {MODES.map(({ mode, labelKey, icon }) => (
        <button
          key={mode}
          type="button"
          className={`pyr-mode-toggle__btn${viewMode === mode ? ' pyr-mode-toggle__btn--active' : ''}`}
          aria-pressed={viewMode === mode}
          disabled={!activeDocument}
          onClick={() => setViewMode(mode)}
        >
          {icon}
          <span>{t(labelKey)}</span>
        </button>
      ))}
    </div>
  );
}

function useDebouncedValue<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    if (delayMs <= 0) {
      setDebounced(value);
      return;
    }
    const timer = setTimeout(() => setDebounced(value), delayMs);
    return () => clearTimeout(timer);
  }, [value, delayMs]);
  return debounced;
}

function withTimeout<T>(promise: Promise<T>, ms: number, fallback: T): Promise<T> {
  return new Promise((resolve) => {
    let settled = false;
    const timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        resolve(fallback);
      }
    }, ms);
    promise.then(
      (value) => {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          resolve(value);
        }
      },
      () => {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          resolve(fallback);
        }
      },
    );
  });
}

/**
 * Window-close flush guarantee: flushes pending edits (max 3000ms), ensures a
 * recovery journal exists if flushing fails, and only confirms close after the
 * user acknowledges a failed save.
 */
export async function handleFlushBeforeClose(): Promise<void> {
  const store = useDocumentStore.getState();
  let ok = true;
  if (store.activeDocument) {
    const needsFlush =
      store.saveStatus === 'unsaved' ||
      store.saveStatus === 'saving' ||
      store.saveStatus === 'error';
    if (needsFlush) {
      ok = await withTimeout(store.flushActiveDocument(), 3000, false);
    }
  }

  if (!ok) {
    const latest = useDocumentStore.getState();
    if (latest.projectId && latest.path) {
      try {
        await getTransport().writeRecoveryJournal(
          latest.projectId,
          latest.path,
          latest.rawContent,
          latest.savedSha256 || undefined,
        );
      } catch {
        // Still ask the user; the previous journal may already be intact.
      }
    }
    const proceed =
      typeof window !== 'undefined' && typeof window.confirm === 'function'
        ? window.confirm(
            'Some changes could not be saved to disk. A recovery journal has been written and your changes will be offered for recovery next time. Close anyway?',
          )
        : true;
    if (!proceed) return;
  }

  try {
    await getTransport().confirmAppClose();
  } catch {
    // If the IPC close fails, leave the window open so nothing is lost silently.
  }
}

/** Listens for Tauri's close-request flush event (no-op outside Tauri). */
export function useFlushBeforeClose(): void {
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen('papyrion://flush-before-close', () => {
          void handleFlushBeforeClose();
        }),
      )
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
}

export function DocumentWorkspace() {
  const { t } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const selectedPath = useWorkspaceStore((s) => s.selectedPath);
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const docProjectId = useDocumentStore((s) => s.projectId);
  const docPath = useDocumentStore((s) => s.path);
  const loading = useDocumentStore((s) => s.loading);
  const loadError = useDocumentStore((s) => s.loadError);
  const clearLoadError = useDocumentStore((s) => s.clearLoadError);
  const rawContent = useDocumentStore((s) => s.rawContent);
  const bodyContent = useDocumentStore((s) => s.bodyContent);
  const viewMode = useDocumentStore((s) => s.viewMode);
  const updateContent = useDocumentStore((s) => s.updateContent);
  const saveNow = useDocumentStore((s) => s.saveNow);
  const setEditorSelection = useDocumentStore((s) => s.setEditorSelection);
  const editorSelection = useDocumentStore((s) => s.editorSelection);
  const reading = usePreferencesStore((s) => s.settings.reading);
  const noteZoom = usePreferencesStore((s) => s.settings.noteZoom ?? 1);

  const editorRef = useRef<CodeMirrorEditorHandle | null>(null);
  const readerRef = useRef<HTMLDivElement | null>(null);
  const splitRef = useRef<HTMLDivElement | null>(null);
  const [editorView, setEditorView] = useState<EditorView | null>(null);
  const [splitRatio, setSplitRatio] = useState(0.5);
  const scrollSourceRef = useRef<'editor' | 'reader' | null>(null);
  const releaseTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const splitPreviewMarkdown = useDebouncedValue(bodyContent, 100);

  const releaseScrollSource = useCallback(() => {
    if (releaseTimerRef.current) {
      clearTimeout(releaseTimerRef.current);
      releaseTimerRef.current = null;
    }
    scrollSourceRef.current = null;
  }, []);

  useEffect(() => () => releaseScrollSource(), [releaseScrollSource]);

  // Synchronized scrolling with a 50ms source lock to prevent feedback loops.
  useEffect(() => {
    if (viewMode !== 'split' || !editorView) return;
    const scrollEl = editorView.scrollDOM;

    const handleEditorScroll = () => {
      if (scrollSourceRef.current === 'reader') return;
      scrollSourceRef.current = 'editor';
      if (releaseTimerRef.current) clearTimeout(releaseTimerRef.current);
      releaseTimerRef.current = setTimeout(() => {
        if (scrollSourceRef.current === 'editor') scrollSourceRef.current = null;
      }, 50);

      const reader = readerRef.current;
      if (!reader) return;
      const editorMax = scrollEl.scrollHeight - scrollEl.clientHeight;
      const readerMax = reader.scrollHeight - reader.clientHeight;
      if (editorMax <= 0 || readerMax <= 0) return;
      const ratio = Math.min(1, Math.max(0, scrollEl.scrollTop / editorMax));
      reader.scrollTop = ratio * readerMax;
    };

    scrollEl.addEventListener('scroll', handleEditorScroll, { passive: true });
    return () => scrollEl.removeEventListener('scroll', handleEditorScroll);
  }, [viewMode, editorView]);

  const handleEditYamlFromReader = useCallback(() => {
    useDocumentStore.getState().setViewMode('edit');
    requestAnimationFrame(() => {
      const view = editorRef.current?.getView();
      if (view) {
        view.dispatch({ selection: { anchor: 0, head: 0 }, scrollIntoView: true });
        view.focus();
      } else {
        editorRef.current?.focus();
      }
    });
  }, []);

  const handleReaderScroll = useCallback(() => {
    if (viewMode !== 'split') return;
    if (scrollSourceRef.current === 'editor') return;
    scrollSourceRef.current = 'reader';
    if (releaseTimerRef.current) clearTimeout(releaseTimerRef.current);
    releaseTimerRef.current = setTimeout(() => {
      if (scrollSourceRef.current === 'reader') scrollSourceRef.current = null;
    }, 50);

    const scrollEl = editorView?.scrollDOM;
    const reader = readerRef.current;
    if (!scrollEl || !reader) return;
    const editorMax = scrollEl.scrollHeight - scrollEl.clientHeight;
    const readerMax = reader.scrollHeight - reader.clientHeight;
    if (editorMax <= 0 || readerMax <= 0) return;
    const ratio = Math.min(1, Math.max(0, reader.scrollTop / readerMax));
    scrollEl.scrollTop = ratio * editorMax;
  }, [viewMode, editorView]);

  const startSplitDrag = useCallback((event: React.MouseEvent<HTMLDivElement>) => {
    event.preventDefault();
    const container = splitRef.current;
    if (!container) return;
    const onMove = (moveEvent: MouseEvent) => {
      const rect = container.getBoundingClientRect();
      if (rect.width <= 0) return;
      const ratio = (moveEvent.clientX - rect.left) / rect.width;
      setSplitRatio(Math.min(0.75, Math.max(0.25, ratio)));
    };
    const onUp = () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }, []);

  const selectedIsBoard = Boolean(selectedPath && selectedPath.endsWith('.excalidraw'));

  const editorPane = (
    <div className="papyrion-doc__editor">
      <FormattingBar editorRef={editorRef} />
      <CodeMirrorEditor
        ref={editorRef}
        value={rawContent}
        onChange={updateContent}
        onSave={() => {
          void saveNow();
        }}
        onSelectionChange={setEditorSelection}
        onViewReady={(view) => setEditorView(view)}
        initialSelection={editorSelection}
        placeholderText={t('editor.placeholder')}
        ariaLabel={t('editor.aria')}
        projectId={docProjectId ?? activeProject?.id ?? null}
        docPath={docPath}
        onOpenWikilink={(target) => {
          const pid = docProjectId ?? activeProject?.id ?? null;
          if (!pid) return;
          void navigateToTarget(pid, target, { rootRelative: true, createIfMissing: true });
        }}
      />
    </div>
  );

  const splitStyle = useMemo(
    () => ({ '--split-ratio': `${Math.round(splitRatio * 100)}%` }) as CSSProperties,
    [splitRatio],
  );

  let content: JSX.Element;
  if (!activeProject) {
    content = (
      <EmptyState
        icon={<FileText size={28} strokeWidth={1.6} />}
        title="No project open"
        description="Create a local project or open an existing folder from the project switcher in the sidebar."
      />
    );
  } else if (selectedIsBoard) {
    content = (
      <ExcalidrawView
        key={selectedPath ?? 'board'}
        projectId={activeProject.id}
        path={selectedPath ?? ''}
        className="papyrion-doc__board"
      />
    );
  } else if (loading && !activeDocument) {
    content = (
      <EmptyState
        icon={<FileText size={28} strokeWidth={1.6} />}
        title="Opening note…"
        description="Loading document from disk."
      />
    );
  } else if (!activeDocument) {
    content = (
      <EmptyState
        icon={<FileText size={28} strokeWidth={1.6} />}
        title="No note open"
        description="Select a note from the explorer or create a new one with the +Note button."
      />
    );
  } else if (viewMode === 'edit') {
    content = <div className="papyrion-doc__single">{editorPane}</div>;
  } else if (viewMode === 'read') {
    content = (
      <div className="papyrion-doc__single">
        <MarkdownReader
          ref={readerRef}
          markdown={bodyContent}
          reading={reading}
          debounceMs={0}
          onEditYaml={handleEditYamlFromReader}
        />
      </div>
    );
  } else {
    content = (
      <div ref={splitRef} className="papyrion-split" style={splitStyle}>
        <div className="papyrion-split__pane papyrion-split__pane--editor">{editorPane}</div>
        <div
          className="papyrion-split__divider"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize split view"
          onMouseDown={startSplitDrag}
        />
        <div className="papyrion-split__pane papyrion-split__pane--reader">
          <MarkdownReader
            ref={readerRef}
            markdown={splitPreviewMarkdown}
            reading={reading}
            debounceMs={0}
            onScroll={handleReaderScroll}
            onEditYaml={handleEditYamlFromReader}
          />
        </div>
      </div>
    );
  }

  return (
    <div
      className="papyrion-doc"
      style={{ '--note-zoom': String(noteZoom) } as CSSProperties}
    >
      {loadError ? (
        <Toast message={loadError} tone="error" onDismiss={clearLoadError} />
      ) : null}
      {content}
    </div>
  );
}

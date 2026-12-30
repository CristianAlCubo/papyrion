import { useEffect, useRef, useState } from 'react';
import { AlertTriangle, Loader2, PenTool } from 'lucide-react';
import { exportToSvg } from '@excalidraw/excalidraw';
import type { ExcalidrawElement } from '@excalidraw/excalidraw/types/element/types';
import type { BinaryFiles } from '@excalidraw/excalidraw/types/types';
import { Button } from '@papyrion/ui';
import { errorMessage, getTransport, normalizeApiError } from '../../lib/transport';
import { baseName } from '../../lib/pathUtils';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { ExcalidrawView } from './ExcalidrawView';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function parseBoardForPreview(jsonContent: string): {
  elements: ExcalidrawElement[];
  appState: Record<string, unknown>;
  files: BinaryFiles;
} | null {
  const parsed: unknown = JSON.parse(jsonContent);
  if (!isRecord(parsed)) return null;
  return {
    elements: Array.isArray(parsed.elements) ? (parsed.elements as ExcalidrawElement[]) : [],
    appState: isRecord(parsed.appState) ? parsed.appState : {},
    files: isRecord(parsed.files) ? (parsed.files as unknown as BinaryFiles) : ({} as BinaryFiles),
  };
}

export interface EmbeddedBoardCardProps {
  projectId: string;
  boardPath: string;
  /** Invoked when the user requests fullscreen editing (before opening the overlay). */
  onEditRequested?: (boardPath: string) => void;
}

export function EmbeddedBoardCard({
  projectId,
  boardPath,
  onEditRequested,
}: EmbeddedBoardCardProps) {
  const [loading, setLoading] = useState(true);
  const [missing, setMissing] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [elementCount, setElementCount] = useState(0);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewSvg, setPreviewSvg] = useState<SVGSVGElement | null>(null);
  const [creating, setCreating] = useState(false);
  const [editOpen, setEditOpen] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);

  const previewRef = useRef<HTMLDivElement | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setMissing(false);
    setLoadError(null);
    setPreviewError(null);
    setPreviewSvg(null);
    void (async () => {
      try {
        const payload = await getTransport().readBoard(projectId, boardPath);
        if (cancelled) return;
        const parsed = parseBoardForPreview(payload.jsonContent);
        if (!parsed) {
          setLoading(false);
          setLoadError('Invalid .excalidraw file');
          return;
        }
        setElementCount(parsed.elements.length);
        const fallbackBackground =
          typeof document !== 'undefined'
            ? getComputedStyle(document.documentElement)
                .getPropertyValue('--color-bg-elevated')
                .trim()
            : '';
        const exportOptions = {
          elements: parsed.elements as unknown as Parameters<typeof exportToSvg>[0]['elements'],
          appState: {
            ...parsed.appState,
            exportBackground: true,
            viewBackgroundColor:
              typeof parsed.appState.viewBackgroundColor === 'string'
                ? parsed.appState.viewBackgroundColor
                : fallbackBackground || 'transparent',
          } as Parameters<typeof exportToSvg>[0]['appState'],
          files: parsed.files as unknown as Parameters<typeof exportToSvg>[0]['files'],
        };
        try {
          const svg = await exportToSvg(exportOptions);
          if (cancelled) return;
          setPreviewSvg(svg);
          setLoading(false);
        } catch (error) {
          if (cancelled) return;
          setLoading(false);
          setPreviewError(errorMessage(error));
        }
      } catch (error) {
        if (cancelled) return;
        setLoading(false);
        const normalized = normalizeApiError(error);
        if (normalized.code === 'NOT_FOUND') {
          setMissing(true);
        } else {
          setLoadError(normalized.message);
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [projectId, boardPath, reloadToken]);

  useEffect(() => {
    const container = previewRef.current;
    if (!container) return;
    if (previewSvg && !loading && !missing && !loadError) {
      container.replaceChildren();
      container.appendChild(previewSvg);
    } else if (!previewSvg) {
      container.replaceChildren();
    }
  }, [previewSvg, loading, missing, loadError]);

  const handleCreateBoard = async () => {
    if (creating) return;
    setCreating(true);
    setLoadError(null);
    try {
      await getTransport().createBoard(projectId, boardPath);
      if (useWorkspaceStore.getState().activeProject?.id === projectId) {
        await useWorkspaceStore.getState().refreshTree();
      }
      if (mountedRef.current) {
        setMissing(false);
        setReloadToken((value) => value + 1);
      }
    } catch (error) {
      if (mountedRef.current) setLoadError(errorMessage(error));
    } finally {
      if (mountedRef.current) setCreating(false);
    }
  };

  const startEditing = () => {
    onEditRequested?.(boardPath);
    setEditOpen(true);
  };

  const boardName = baseName(boardPath);

  return (
    <div className="papyrion-board-card" data-board-path={boardPath}>
      <div className="papyrion-board-card__header">
        <span className="papyrion-board-card__title">
          <PenTool size={14} strokeWidth={1.6} />
          {boardName}
        </span>
        {!missing && !loadError ? (
          <span className="papyrion-board-card__count">
            {elementCount} element{elementCount === 1 ? '' : 's'}
          </span>
        ) : null}
        {!missing && !loadError ? (
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<PenTool size={13} strokeWidth={1.6} />}
            onClick={startEditing}
          >
            Edit Board
          </Button>
        ) : null}
      </div>

      {loading ? (
        <div className="papyrion-board-card__status">
          <Loader2 size={15} strokeWidth={1.6} className="pyr-spin" /> Loading board preview…
        </div>
      ) : missing ? (
        <div className="papyrion-board-card__missing">
          <button
            type="button"
            className="pyr-btn pyr-btn--primary pyr-btn--sm"
            disabled={creating}
            onClick={() => void handleCreateBoard()}
          >
            {creating ? 'Creating…' : 'Board not found — Create Board'}
          </button>
        </div>
      ) : loadError ? (
        <div className="papyrion-board-card__status papyrion-board-card__status--error">
          <AlertTriangle size={15} strokeWidth={1.6} />
          <span>{loadError}</span>
          <Button variant="ghost" size="sm" onClick={() => setReloadToken((v) => v + 1)}>
            Retry
          </Button>
        </div>
      ) : (
        <div className="papyrion-board-card__body">
          <div
            ref={previewRef}
            className="papyrion-board-card__preview"
            aria-label={`Preview of ${boardName}`}
          />
          {previewError ? (
            <span className="papyrion-board-card__preview-error">
              Preview unavailable: {previewError}
            </span>
          ) : null}
        </div>
      )}

      {editOpen ? (
        <div
          className="papyrion-board-overlay"
          role="dialog"
          aria-modal="true"
          aria-label={`Edit ${boardName}`}
        >
          <div className="papyrion-board-overlay__body">
            <ExcalidrawView
              projectId={projectId}
              path={boardPath}
              onClose={() => {
                setEditOpen(false);
                setReloadToken((value) => value + 1);
              }}
              onSaved={() => {
                setReloadToken((value) => value + 1);
              }}
            />
          </div>
        </div>
      ) : null}
    </div>
  );
}

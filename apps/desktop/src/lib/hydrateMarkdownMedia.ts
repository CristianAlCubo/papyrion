import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { MediaRenderer } from '../features/reader/MediaRenderer';
import type { MediaKind } from './pathUtils';
import { resolveProjectPath } from './pathUtils';
import { EmbeddedBoardCard } from '../features/whiteboard/EmbeddedBoardCard';

const MEDIA_KINDS: MediaKind[] = ['image', 'video', 'audio', 'attachment'];

export interface MarkdownMediaHydrationContext {
  projectId: string | null;
  docPath: string | null;
}

/**
 * Mounts interactive React media players and embedded Excalidraw boards into
 * server-rendered Markdown HTML placeholders (`.papyrion-media-slot` and
 * `.papyrion-board-embed`).
 *
 * Returns a cleanup function that unmounts every React root and restores the
 * placeholder elements.
 */
export function hydrateMarkdownMedia(
  root: HTMLElement,
  ctx: MarkdownMediaHydrationContext,
): () => void {
  if (!ctx.projectId) return () => undefined;

  const roots: Root[] = [];
  const cleanups: Array<() => void> = [];

  const mediaSlots = root.querySelectorAll<HTMLElement>('.papyrion-media-slot');
  mediaSlots.forEach((slot) => {
    if (slot.dataset.papyrionHydrated === 'true') return;
    const src = slot.getAttribute('data-media-src') ?? '';
    if (!src) return;
    slot.dataset.papyrionHydrated = 'true';
    const kindAttr = slot.getAttribute('data-media-kind');
    const kind: MediaKind | 'auto' = MEDIA_KINDS.includes(kindAttr as MediaKind)
      ? (kindAttr as MediaKind)
      : 'auto';
    const alt = slot.getAttribute('data-media-alt') ?? '';
    const title = slot.getAttribute('data-media-title') || undefined;
    const rootRelative = slot.getAttribute('data-media-root-relative') === 'true';

    const mount = document.createElement('div');
    mount.className = 'papyrion-media__mount';
    slot.appendChild(mount);
    const reactRoot = createRoot(mount);
    roots.push(reactRoot);
    reactRoot.render(
      createElement(MediaRenderer, {
        src,
        alt,
        title,
        kind,
        projectId: ctx.projectId,
        docPath: ctx.docPath,
        rootRelative,
      }),
    );
    cleanups.push(() => {
      queueMicrotask(() => {
        try {
          reactRoot.unmount();
        } catch {
          // React root may already be unmounted (e.g. parent content replaced).
        }
      });
      delete slot.dataset.papyrionHydrated;
    });
  });

  const boardSlots = root.querySelectorAll<HTMLElement>('.papyrion-board-embed');
  boardSlots.forEach((slot) => {
    if (slot.dataset.papyrionHydrated === 'true') return;
    const rawPath = slot.getAttribute('data-board-path') ?? '';
    if (!rawPath) return;
    slot.dataset.papyrionHydrated = 'true';
    const rootRelative = slot.getAttribute('data-board-root-relative') !== 'false';
    const resolved = resolveProjectPath(ctx.docPath, rawPath, { rootRelative }) ?? rawPath;

    const mount = document.createElement('div');
    mount.className = 'papyrion-board-embed__mount';
    slot.appendChild(mount);
    const reactRoot = createRoot(mount);
    roots.push(reactRoot);
    reactRoot.render(
      createElement(EmbeddedBoardCard, {
        projectId: ctx.projectId ?? '',
        boardPath: resolved,
      }),
    );
    cleanups.push(() => {
      queueMicrotask(() => {
        try {
          reactRoot.unmount();
        } catch {
          // ignore already-unmounted roots
        }
      });
      delete slot.dataset.papyrionHydrated;
    });
  });

  return () => {
    for (const cleanup of cleanups) cleanup();
  };
}

import { forwardRef, memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { MouseEvent as ReactMouseEvent } from 'react';
import type { ReadingPreferences } from '@papyrion/shared';
import { renderMarkdownToHtml } from '../../lib/markdownRender';
import { readingPreferencesToStyle } from '../../lib/readingPreferences';
import { hydrateMarkdownMedia } from '../../lib/hydrateMarkdownMedia';
import { flattenFileNodes, resolveLinkTarget } from '../../lib/navigation';
import { navigateToTarget } from '../../lib/navigate';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { DocumentPropertiesHeader } from '../properties/DocumentPropertiesHeader';

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

const MemoizedReaderContent = memo(function MemoizedReaderContent({ html }: { html: string }) {
  const markup = useMemo(() => ({ __html: html }), [html]);
  return <div className="papyrion-reader-content" dangerouslySetInnerHTML={markup} />;
});

export interface MarkdownReaderProps {
  markdown: string;
  reading: ReadingPreferences;
  /** Debounce for Split View syntax/KaTeX/Shiki rendering; 0 = immediate. */
  debounceMs?: number;
  className?: string;
  onScroll?: () => void;
  onWikilinkClick?: (target: string) => void;
  showDocumentProperties?: boolean;
  onEditYaml?: () => void;
}

export const MarkdownReader = forwardRef<HTMLDivElement, MarkdownReaderProps>(
  function MarkdownReader(
    {
      markdown,
      reading,
      debounceMs = 0,
      className,
      onScroll,
      onWikilinkClick,
      showDocumentProperties = true,
      onEditYaml,
    },
    ref,
  ) {
    const [html, setHtml] = useState('');
    const rootRef = useRef<HTMLDivElement | null>(null);
    const projectId = useDocumentStore((s) => s.projectId);
    const docPath = useDocumentStore((s) => s.path);
    const metadata = useDocumentStore((s) => s.metadata);
    const noteZoom = usePreferencesStore((s) => s.settings.noteZoom ?? 1);
    const tree = useWorkspaceStore((s) => s.tree);
    const hasMetadata = Boolean(
      metadata.title ||
        metadata.description ||
        metadata.created ||
        metadata.updated ||
        metadata.status ||
        metadata.parseError ||
        metadata.tags.length > 0 ||
        metadata.customFields.length > 0,
    );

    useEffect(() => {
      let cancelled = false;
      const run = () => {
        void renderMarkdownToHtml(markdown)
          .then((rendered) => {
            if (!cancelled) setHtml(rendered);
          })
          .catch(() => {
            if (!cancelled) {
              setHtml(`<p>${escapeHtml(markdown)}</p>`);
            }
          });
      };

      if (debounceMs > 0) {
        const timer = setTimeout(run, debounceMs);
        return () => {
          cancelled = true;
          clearTimeout(timer);
        };
      }
      run();
      return () => {
        cancelled = true;
      };
    }, [markdown, debounceMs]);

    // Mount React media players / embedded Excalidraw boards into placeholders.
    useEffect(() => {
      const root = rootRef.current;
      if (!root) return;
      return hydrateMarkdownMedia(root, { projectId, docPath });
    }, [html, projectId, docPath]);

    // Mark broken internal references and annotate resolved target paths.
    useEffect(() => {
      const root = rootRef.current;
      if (!root) return;
      const files = flattenFileNodes(tree);

      root.querySelectorAll<HTMLAnchorElement>('a.papyrion-wikilink').forEach((anchor) => {
        const rawTarget = anchor.getAttribute('data-target') ?? '';
        const resolved = resolveLinkTarget(files, docPath, rawTarget, { rootRelative: true });
        anchor.dataset.resolvedPath = resolved.path;
        if (!resolved.exists) {
          anchor.classList.add('papyrion-wikilink--broken');
          anchor.setAttribute('title', 'Broken reference — click to create note');
          anchor.dataset.broken = 'true';
        } else {
          anchor.classList.remove('papyrion-wikilink--broken');
          anchor.removeAttribute('title');
          anchor.dataset.broken = 'false';
        }
      });

      root.querySelectorAll<HTMLAnchorElement>('a[href]').forEach((anchor) => {
        if (anchor.classList.contains('papyrion-wikilink')) return;
        const href = anchor.getAttribute('href') ?? '';
        if (!href || href.startsWith('#') || /^[a-z][a-z0-9+.-]*:/i.test(href)) return;
        if (!/\.(md|markdown)(?:[#?]|$)/i.test(href)) return;
        const resolved = resolveLinkTarget(files, docPath, href, { rootRelative: false });
        anchor.dataset.resolvedPath = resolved.path;
        if (!resolved.exists) {
          anchor.classList.add('papyrion-link--broken');
          anchor.setAttribute('title', 'Broken reference — click to create note');
          anchor.dataset.broken = 'true';
        } else {
          anchor.classList.remove('papyrion-link--broken');
          anchor.removeAttribute('title');
          anchor.dataset.broken = 'false';
        }
      });
    }, [html, tree, docPath]);

    const scopeStyle = useMemo(
      () => readingPreferencesToStyle(reading, noteZoom),
      [reading, noteZoom],
    );

    const handleClick = useCallback(
      (event: ReactMouseEvent<HTMLDivElement>) => {
        const target = event.target as HTMLElement | null;
        const anchor = target?.closest?.('a') as HTMLAnchorElement | null;
        if (!anchor) return;

        if (anchor.classList.contains('papyrion-wikilink')) {
          event.preventDefault();
          const rawTarget = anchor.getAttribute('data-target') ?? '';
          if (!rawTarget) return;
          if (onWikilinkClick) {
            onWikilinkClick(rawTarget);
            return;
          }
          const store = useDocumentStore.getState();
          const workspace = useWorkspaceStore.getState();
          const pid = store.projectId ?? workspace.activeProject?.id ?? null;
          if (!pid) return;
          const resolved = resolveLinkTarget(
            flattenFileNodes(workspace.tree),
            store.path,
            rawTarget,
            { rootRelative: true },
          );
          void navigateToTarget(pid, rawTarget, {
            rootRelative: true,
            createIfMissing: !resolved.exists,
          });
          return;
        }

        const href = anchor.getAttribute('href') ?? '';
        // Allow heading anchors, external URLs, mailto:, papyrion-asset:// etc.
        if (!href || href.startsWith('#') || /^[a-z][a-z0-9+.-]*:/i.test(href)) return;
        if (/\.(md|markdown)(?:[#?]|$)/i.test(href)) {
          event.preventDefault();
          const store = useDocumentStore.getState();
          const workspace = useWorkspaceStore.getState();
          const pid = store.projectId ?? workspace.activeProject?.id ?? null;
          if (!pid) return;
          const resolved = resolveLinkTarget(
            flattenFileNodes(workspace.tree),
            store.path,
            href,
            { rootRelative: false },
          );
          void navigateToTarget(pid, href, {
            rootRelative: false,
            sourceDocPath: store.path,
            createIfMissing: !resolved.exists,
          });
        }
      },
      [onWikilinkClick],
    );

    return (
      <div
        ref={(node) => {
          rootRef.current = node;
          if (typeof ref === 'function') ref(node);
          else if (ref) ref.current = node;
        }}
        className={`papyrion-reader-scope${
          showDocumentProperties && hasMetadata ? ' papyrion-reader-scope--with-header' : ''
        }${className ? ` ${className}` : ''}`}
        data-code-theme={reading.codeTheme}
        style={scopeStyle}
        onScroll={onScroll}
        onClick={handleClick}
      >
        {showDocumentProperties && hasMetadata ? (
          <div className="papyrion-reader-header-slot">
            <DocumentPropertiesHeader onEditYaml={onEditYaml} />
          </div>
        ) : null}
        <MemoizedReaderContent html={html} />
      </div>
    );
  },
);

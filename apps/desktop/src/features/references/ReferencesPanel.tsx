import { Fragment, useCallback, useEffect, useMemo, useState } from 'react';
import { ChevronDown, ChevronRight, FilePlus2, Link2, Unlink } from 'lucide-react';
import { Badge } from '@papyrion/ui';
import type { BrokenLinkEntry, DocumentLinksPayload } from '@papyrion/shared';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { errorMessage, getTransport } from '../../lib/transport';
import { flattenFileNodes, parseWikilinkToken, resolveLinkTarget, titleFromRawLink } from '../../lib/navigation';
import { useI18n } from '../../i18n/useI18n';

const EMPTY_LINKS: DocumentLinksPayload = { outgoing: [], backlinks: [] };

function highlightLinks(excerpt: string) {
  const parts = excerpt.split(/(!?\[\[[^\]]+\]\])/g);
  return parts.map((part, index) => {
    if (/^!?\[\[[^\]]+\]\]$/.test(part)) {
      return (
        <mark key={`${index}-${part}`} className="pyr-ref-excerpt__mark">
          {part}
        </mark>
      );
    }
    return <Fragment key={`${index}-${part.slice(0, 8)}`}>{part}</Fragment>;
  });
}

export function ReferencesPanel() {
  const { t } = useI18n();
  const projectId = useDocumentStore((s) => s.projectId);
  const docPath = useDocumentStore((s) => s.path);
  const savedSha256 = useDocumentStore((s) => s.savedSha256);
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const tree = useWorkspaceStore((s) => s.tree);

  const [links, setLinks] = useState<DocumentLinksPayload>(EMPTY_LINKS);
  const [brokenLinks, setBrokenLinks] = useState<BrokenLinkEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [brokenOpen, setBrokenOpen] = useState(true);
  const [creatingKey, setCreatingKey] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!projectId || !docPath) {
      setLinks(EMPTY_LINKS);
      setBrokenLinks([]);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    void Promise.all([
      getTransport().getDocumentLinks(projectId, docPath),
      getTransport().listBrokenLinks(projectId),
    ])
      .then(([linkPayload, broken]) => {
        if (cancelled) return;
        setLinks(linkPayload);
        setBrokenLinks(broken);
        setLoading(false);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(errorMessage(err));
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [projectId, docPath, tree, savedSha256, reloadToken]);

  const files = useMemo(() => flattenFileNodes(tree), [tree]);

  const openNote = useCallback(
    async (targetPath: string) => {
      if (!projectId) return;
      useWorkspaceStore.getState().selectPath(targetPath);
      await useDocumentStore.getState().openDocument(projectId, targetPath);
    },
    [projectId],
  );

  const createMissingNote = useCallback(
    async (entry: BrokenLinkEntry) => {
      if (!projectId) return;
      const key = `${entry.sourcePath}:${entry.line}:${entry.rawText}`;
      setCreatingKey(key);
      setError(null);
      setNotice(null);
      try {
        const parsed = parseWikilinkToken(entry.rawText);
        const rawTarget = parsed.target || entry.rawText;
        const resolved = resolveLinkTarget(files, entry.sourcePath, rawTarget, {
          rootRelative: true,
        });
        const targetPath = resolved.path;
        if (!targetPath) throw new Error(t('references.resolveError'));
        await getTransport().createDocument(projectId, targetPath, titleFromRawLink(entry.rawText));
        if (activeProject?.id === projectId) {
          await useWorkspaceStore.getState().refreshTree();
        }
        setNotice(t('references.created', { path: targetPath }));
        setReloadToken((value) => value + 1);
      } catch (err) {
        setError(errorMessage(err));
      } finally {
        setCreatingKey(null);
      }
    },
    [projectId, files, activeProject],
  );

  if (!projectId || !docPath) {
    return (
      <div className="pyr-refs-empty">
        <Link2 size={20} strokeWidth={1.6} />
        <p>{t('references.emptyState')}</p>
      </div>
    );
  }

  return (
    <div className="pyr-refs">
      {error ? <p className="pyr-field__error">{error}</p> : null}
      {notice ? <p className="pyr-refs__notice">{notice}</p> : null}

      <section className="pyr-refs__section" aria-label={t('references.backlinks')}>
        <h3 className="pyr-refs__heading">
          {t('references.backlinks')} <span className="pyr-refs__count">{links.backlinks.length}</span>
        </h3>
        {loading && links.backlinks.length === 0 ? (
          <p className="pyr-refs__hint">{t('references.loading')}</p>
        ) : links.backlinks.length === 0 ? (
          <p className="pyr-refs__hint">{t('references.noBacklinks')}</p>
        ) : (
          <ul className="pyr-refs__list">
            {links.backlinks.map((entry, index) => (
              <li key={`${entry.sourcePath}-${entry.line}-${index}`}>
                <button
                  type="button"
                  className="pyr-ref-backlink"
                  onClick={() => void openNote(entry.sourcePath)}
                >
                  <span className="pyr-ref-backlink__top">
                    <span className="pyr-ref-backlink__title">
                      {entry.sourceTitle || entry.sourcePath}
                    </span>
                    <span className="pyr-ref-backlink__line">{t('references.lineShort', { line: entry.line })}</span>
                  </span>
                  <span className="pyr-ref-backlink__path">{entry.sourcePath}</span>
                  {entry.excerpt ? (
                    <span className="pyr-ref-backlink__excerpt">{highlightLinks(entry.excerpt)}</span>
                  ) : null}
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="pyr-refs__section" aria-label={t('references.outgoing')}>
        <h3 className="pyr-refs__heading">
          {t('references.outgoing')} <span className="pyr-refs__count">{links.outgoing.length}</span>
        </h3>
        {loading && links.outgoing.length === 0 ? (
          <p className="pyr-refs__hint">{t('references.loadingOutgoing')}</p>
        ) : links.outgoing.length === 0 ? (
          <p className="pyr-refs__hint">{t('references.noOutgoing')}</p>
        ) : (
          <ul className="pyr-refs__list">
            {links.outgoing.map((link, index) => (
              <li className="pyr-ref-outgoing" key={`${link.rawText}-${link.line}-${index}`}>
                <span className="pyr-ref-outgoing__line">{t('references.lineShort', { line: link.line })}</span>
                {link.isBroken || !link.targetPath ? (
                  <span className="pyr-ref-outgoing__broken">
                    <span className="pyr-ref-outgoing__raw">{link.rawText}</span>
                    <Badge tone="danger">{t('references.brokenBadge')}</Badge>
                  </span>
                ) : (
                  <button
                    type="button"
                    className="pyr-ref-outgoing__resolved"
                    onClick={() => void openNote(link.targetPath ?? '')}
                    title={link.targetPath}
                  >
                    <span className="pyr-ref-outgoing__raw">{link.rawText}</span>
                    <span className="pyr-ref-outgoing__target">{link.targetPath}</span>
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="pyr-refs__section" aria-label={t('references.broken')}>
        <button
          type="button"
          className="pyr-refs__collapse"
          aria-expanded={brokenOpen}
          onClick={() => setBrokenOpen((open) => !open)}
        >
          {brokenOpen ? (
            <ChevronDown size={13} strokeWidth={1.6} />
          ) : (
            <ChevronRight size={13} strokeWidth={1.6} />
          )}
          <span>
            {t('references.broken')} <span className="pyr-refs__count">{brokenLinks.length}</span>
          </span>
        </button>
        {brokenOpen ? (
          brokenLinks.length === 0 ? (
            <p className="pyr-refs__hint">{t('references.noBroken')}</p>
          ) : (
            <ul className="pyr-refs__list">
              {brokenLinks.map((entry, index) => {
                const key = `${entry.sourcePath}:${entry.line}:${entry.rawText}`;
                return (
                  <li className="pyr-ref-broken" key={`${key}-${index}`}>
                    <div className="pyr-ref-broken__meta">
                      <Unlink size={13} strokeWidth={1.6} />
                      <span className="pyr-ref-broken__raw">{entry.rawText}</span>
                    </div>
                    <div className="pyr-ref-broken__source">
                      {entry.sourceTitle || entry.sourcePath} · L{entry.line}
                    </div>
                    <button
                      type="button"
                      className="pyr-btn pyr-btn--secondary pyr-btn--sm"
                      disabled={creatingKey === key}
                      onClick={() => void createMissingNote(entry)}
                    >
                      <FilePlus2 size={13} strokeWidth={1.6} />
                      {creatingKey === key ? t('references.creating') : t('references.createMissing')}
                    </button>
                  </li>
                );
              })}
            </ul>
          )
        ) : null}
      </section>
    </div>
  );
}

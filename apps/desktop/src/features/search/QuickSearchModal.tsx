import { Fragment, useEffect, useMemo, useRef } from 'react';
import type { KeyboardEvent as ReactKeyboardEvent } from 'react';
import { Loader2, Search, X } from 'lucide-react';
import { Badge } from '@papyrion/ui';
import type { SearchHit } from '@papyrion/shared';
import { useSearchStore, hasActiveFilters } from '../../stores/useSearchStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useI18n } from '../../i18n/useI18n';

const SEARCH_DEBOUNCE_MS = 120;

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function highlightExcerpt(excerpt: string, query: string) {
  const trimmed = query.trim();
  if (!trimmed) return excerpt;
  const tokens = trimmed.split(/\s+/).filter((token) => token.length > 0);
  if (tokens.length === 0) return excerpt;
  const pattern = new RegExp(`(${tokens.map(escapeRegExp).join('|')})`, 'gi');
  const parts = excerpt.split(pattern);
  return parts.map((part, index) => {
    const isMatch = tokens.some((token) => token.toLowerCase() === part.toLowerCase());
    return isMatch ? (
      <mark key={`${index}-${part}`} className="pyr-search-hit__mark">
        {part}
      </mark>
    ) : (
      <Fragment key={`${index}-${part.slice(0, 8)}`}>{part}</Fragment>
    );
  });
}

export function QuickSearchModal() {
  const { t } = useI18n();
  const open = useSearchStore((s) => s.open);
  const scope = useSearchStore((s) => s.scope);
  const text = useSearchStore((s) => s.text);
  const filters = useSearchStore((s) => s.filters);
  const hits = useSearchStore((s) => s.hits);
  const loading = useSearchStore((s) => s.loading);
  const error = useSearchStore((s) => s.error);
  const selectedIndex = useSearchStore((s) => s.selectedIndex);
  const facets = useSearchStore((s) => s.facets);
  const setScope = useSearchStore((s) => s.setScope);
  const setText = useSearchStore((s) => s.setText);
  const setFilters = useSearchStore((s) => s.setFilters);
  const clearFilters = useSearchStore((s) => s.clearFilters);
  const setSelectedIndex = useSearchStore((s) => s.setSelectedIndex);
  const loadFacets = useSearchStore((s) => s.loadFacets);
  const runSearch = useSearchStore((s) => s.runSearch);
  const closeModal = useSearchStore((s) => s.closeModal);

  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const projects = useWorkspaceStore((s) => s.projects);
  const activeProjectId = activeProject?.id ?? null;
  const inputRef = useRef<HTMLInputElement | null>(null);

  const filterActive = hasActiveFilters(filters);
  const hasQuery = text.trim().length > 0 || filterActive;

  useEffect(() => {
    if (!open) return;
    const handle = setTimeout(() => {
      inputRef.current?.focus();
    }, 0);
    return () => clearTimeout(handle);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    void loadFacets(activeProjectId);
  }, [open, activeProjectId, loadFacets]);

  useEffect(() => {
    if (!open) return;
    const timer = setTimeout(() => {
      void runSearch(activeProjectId);
    }, SEARCH_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  }, [open, text, scope, filters, activeProjectId, runSearch]);

  useEffect(() => {
    if (selectedIndex >= hits.length && hits.length > 0) {
      setSelectedIndex(hits.length - 1);
    }
  }, [hits, selectedIndex, setSelectedIndex]);

  const projectNameFor = useMemo(() => {
    const map = new Map<string, string>();
    for (const project of projects) map.set(project.id, project.name);
    if (activeProject) map.set(activeProject.id, activeProject.name);
    return (hit: SearchHit) => hit.projectName || map.get(hit.projectId) || hit.projectId;
  }, [projects, activeProject]);

  if (!open) return null;

  const selectHit = async (hit: SearchHit) => {
    closeModal();
    const docStore = useDocumentStore.getState();
    await docStore.flushActiveDocument();
    const workspace = useWorkspaceStore.getState();
    if (!workspace.activeProject || workspace.activeProject.id !== hit.projectId) {
      const target =
        workspace.projects.find((project) => project.id === hit.projectId) ??
        (workspace.activeProject && workspace.activeProject.id === hit.projectId
          ? workspace.activeProject
          : undefined);
      if (target) {
        await workspace.activateProject(target);
      }
    }
    useWorkspaceStore.getState().selectPath(hit.path);
    await useDocumentStore.getState().openDocument(hit.projectId, hit.path);
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (hits.length > 0) {
        setSelectedIndex((selectedIndex + 1) % hits.length);
      }
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (hits.length > 0) {
        setSelectedIndex((selectedIndex - 1 + hits.length) % hits.length);
      }
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const hit = hits[selectedIndex];
      if (hit) void selectHit(hit);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      closeModal();
    }
  };

  return (
    <div
      className="pyr-search-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) closeModal();
      }}
    >
      <div
        className="pyr-search-modal"
        role="dialog"
        aria-modal="true"
        aria-label={t('search.dialog')}
      >
        <div className="pyr-search-modal__input-row">
          <Search size={16} strokeWidth={1.6} className="pyr-search-modal__icon" />
          <input
            ref={inputRef}
            className="pyr-search-modal__input"
            aria-label={t('search.inputAria')}
            placeholder={t('search.placeholder')}
            value={text}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={handleKeyDown}
          />
          <button
            type="button"
            className="papyrion-icon-btn"
            aria-label={t('search.closeSearch')}
            onClick={closeModal}
          >
            <X size={16} strokeWidth={1.6} />
          </button>
        </div>

        <div className="pyr-search-modal__controls">
          <div className="pyr-search-scope" role="group" aria-label={t('search.scopeAria')}>
            <button
              type="button"
              className={`pyr-search-scope__btn${scope === 'project' ? ' pyr-search-scope__btn--active' : ''}`}
              aria-pressed={scope === 'project'}
              onClick={() => setScope('project')}
            >
              {t('search.scopeProject')}
            </button>
            <button
              type="button"
              className={`pyr-search-scope__btn${scope === 'all' ? ' pyr-search-scope__btn--active' : ''}`}
              aria-pressed={scope === 'all'}
              onClick={() => setScope('all')}
            >
              {t('search.scopeAll')}
            </button>
          </div>

          <div className="pyr-search-filters">
            <label className="pyr-search-pill">
              <span>{t('search.tagLabel')}</span>
              <select
                className="pyr-search-pill__select"
                aria-label={t('search.tagFilterAria')}
                value={filters.tag ?? ''}
                onChange={(event) => setFilters({ tag: event.target.value || undefined })}
              >
                <option value="">{t('search.anyTag')}</option>
                {facets.tags.map((tag) => (
                  <option key={tag} value={tag}>
                    {tag}
                  </option>
                ))}
              </select>
            </label>
            <label className="pyr-search-pill">
              <span>{t('search.statusLabel')}</span>
              <select
                className="pyr-search-pill__select"
                aria-label={t('search.statusFilterAria')}
                value={filters.status ?? ''}
                onChange={(event) => setFilters({ status: event.target.value || undefined })}
              >
                <option value="">{t('search.anyStatus')}</option>
                {facets.statuses.map((status) => (
                  <option key={status} value={status}>
                    {status}
                  </option>
                ))}
              </select>
            </label>
            <label className="pyr-search-pill">
              <span>{t('search.customProperty')}</span>
              <select
                className="pyr-search-pill__select"
                aria-label={t('search.customPropertyFilterAria')}
                value={filters.customKey ?? ''}
                onChange={(event) => setFilters({ customKey: event.target.value || undefined })}
              >
                <option value="">{t('search.anyProperty')}</option>
                {facets.customKeys.map((key) => (
                  <option key={key} value={key}>
                    {key}
                  </option>
                ))}
              </select>
              <input
                className="pyr-search-pill__value"
                aria-label={t('search.customPropertyValueAria')}
                placeholder={t('search.valuePlaceholder')}
                value={filters.customValue ?? ''}
                disabled={!filters.customKey}
                onChange={(event) => setFilters({ customValue: event.target.value || undefined })}
              />
            </label>
            {filterActive ? (
              <button
                type="button"
                className="pyr-btn pyr-btn--ghost pyr-btn--sm"
                onClick={clearFilters}
              >
                {t('search.clearFilters')}
              </button>
            ) : null}
          </div>
        </div>

        <div className="pyr-search-modal__results" role="listbox" aria-label={t('search.resultsAria')}>
          {loading ? (
            <div className="pyr-search-modal__state">
              <Loader2 size={15} strokeWidth={1.6} className="pyr-spin" /> {t('search.searching')}
            </div>
          ) : error ? (
            <div className="pyr-search-modal__state pyr-search-modal__state--error">{error}</div>
          ) : !hasQuery ? (
            <div className="pyr-search-modal__state">
              {t('search.typeToSearch')}
            </div>
          ) : hits.length === 0 ? (
            <div className="pyr-search-modal__state">{t('search.noResults')}</div>
          ) : (
            hits.map((hit, index) => (
              <button
                key={`${hit.projectId}:${hit.path}`}
                type="button"
                role="option"
                aria-selected={index === selectedIndex}
                className={`pyr-search-hit${index === selectedIndex ? ' pyr-search-hit--selected' : ''}`}
                onMouseEnter={() => setSelectedIndex(index)}
                onClick={() => void selectHit(hit)}
              >
                <span className="pyr-search-hit__top">
                  <span className="pyr-search-hit__title">{hit.title || hit.path}</span>
                  {scope === 'all' ? (
                    <Badge tone="copper" className="pyr-search-hit__project">
                      {projectNameFor(hit)}
                    </Badge>
                  ) : null}
                  {hit.status ? <Badge tone="slate">{hit.status}</Badge> : null}
                  {hit.tags.slice(0, 3).map((tag) => (
                    <Badge key={tag} tone="neutral">
                      #{tag}
                    </Badge>
                  ))}
                </span>
                <span className="pyr-search-hit__path">{hit.path}</span>
                {hit.excerpt ? (
                  <span className="pyr-search-hit__excerpt">
                    {highlightExcerpt(hit.excerpt, text)}
                  </span>
                ) : null}
                <span className="pyr-search-hit__matched">
                  {hit.matchedIn.map((field) => (
                    <span key={field} className="pyr-search-hit__matched-tag">
                      {field}
                    </span>
                  ))}
                </span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

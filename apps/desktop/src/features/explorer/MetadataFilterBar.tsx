import { useEffect, useState } from 'react';
import { Filter, X } from 'lucide-react';
import type { MetadataFacets, SearchFilter } from '@papyrion/shared';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useExplorerFilterStore } from '../../stores/useExplorerFilterStore';
import { getTransport } from '../../lib/transport';
import { useI18n } from '../../i18n/useI18n';

const EMPTY_FACETS: MetadataFacets = { tags: [], statuses: [], customKeys: [] };

export function MetadataFilterBar() {
  const { t } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const setFiltered = useExplorerFilterStore((s) => s.setFiltered);
  const clearFilter = useExplorerFilterStore((s) => s.clear);
  const activeFilter = useExplorerFilterStore((s) => s.filter);

  const [expanded, setExpanded] = useState(false);
  const [facets, setFacets] = useState<MetadataFacets>(EMPTY_FACETS);
  const [tag, setTag] = useState('');
  const [status, setStatus] = useState('');
  const [customKey, setCustomKey] = useState('');
  const [customValue, setCustomValue] = useState('');

  const projectId = activeProject?.id ?? null;

  useEffect(() => {
    setTag('');
    setStatus('');
    setCustomKey('');
    setCustomValue('');
    clearFilter();
    if (!projectId) {
      setFacets(EMPTY_FACETS);
      return;
    }
    let cancelled = false;
    void getTransport()
      .listMetadataFacets(projectId)
      .then((result) => {
        if (!cancelled) setFacets(result);
      })
      .catch(() => {
        if (!cancelled) setFacets(EMPTY_FACETS);
      });
    return () => {
      cancelled = true;
    };
  }, [projectId, clearFilter]);

  useEffect(() => {
    if (!projectId) return;
    const hasFilter = Boolean(tag || status || (customKey.trim() && customValue.trim()));
    if (!hasFilter) {
      clearFilter();
      return;
    }
    let cancelled = false;
    const filter: SearchFilter = {
      projectIds: [projectId],
      tags: tag ? [tag] : undefined,
      status: status || undefined,
      customProperty:
        customKey.trim() && customValue.trim()
          ? { key: customKey.trim(), value: customValue.trim() }
          : undefined,
    };
    void getTransport()
      .searchDocuments({ text: '', filter, limit: 500 })
      .then((hits) => {
        if (cancelled) return;
        setFiltered(filter, hits.map((hit) => hit.path));
      })
      .catch(() => {
        if (!cancelled) {
          // Keep the tree intact if the filter query fails.
        }
      });
    return () => {
      cancelled = true;
    };
  }, [projectId, tag, status, customKey, customValue, setFiltered, clearFilter]);

  const clearAll = () => {
    setTag('');
    setStatus('');
    setCustomKey('');
    setCustomValue('');
    clearFilter();
  };

  const activeCount =
    (activeFilter?.tags?.length ?? 0) +
    (activeFilter?.status ? 1 : 0) +
    (activeFilter?.customProperty ? 1 : 0);

  return (
    <div className="papyrion-filterbar">
      <button
        type="button"
        className="papyrion-filterbar__toggle"
        aria-expanded={expanded}
        aria-label={t('filters.toggleAria')}
        onClick={() => setExpanded((open) => !open)}
      >
        <Filter size={13} strokeWidth={1.6} />
        <span>{t('filters.filter')}</span>
        {activeCount > 0 ? <span className="papyrion-filterbar__count">{activeCount}</span> : null}
      </button>

      {expanded ? (
        <div className="papyrion-filterbar__panel">
          <div className="papyrion-filterbar__row">
            <label className="papyrion-filterbar__label" htmlFor="explorer-filter-tag">
              {t('filters.tagLabel')}
            </label>
            <select
              id="explorer-filter-tag"
              className="pyr-select"
              value={tag}
              onChange={(event) => setTag(event.target.value)}
            >
              <option value="">{t('filters.anyTag')}</option>
              {facets.tags.map((item) => (
                <option key={item} value={item}>
                  {item}
                </option>
              ))}
            </select>
          </div>
          <div className="papyrion-filterbar__row">
            <label className="papyrion-filterbar__label" htmlFor="explorer-filter-status">
              {t('filters.statusLabel')}
            </label>
            <select
              id="explorer-filter-status"
              className="pyr-select"
              value={status}
              onChange={(event) => setStatus(event.target.value)}
            >
              <option value="">{t('filters.anyStatus')}</option>
              {facets.statuses.map((item) => (
                <option key={item} value={item}>
                  {item}
                </option>
              ))}
            </select>
          </div>
          <div className="papyrion-filterbar__row">
            <label className="papyrion-filterbar__label" htmlFor="explorer-filter-key">
              {t('filters.propertyLabel')}
            </label>
            <div className="papyrion-filterbar__pair">
              <input
                id="explorer-filter-key"
                className="pyr-input"
                list="explorer-filter-keys"
                placeholder={t('filters.keyPlaceholder')}
                value={customKey}
                onChange={(event) => setCustomKey(event.target.value)}
              />
              <input
                className="pyr-input"
                aria-label={t('filters.customValueAria')}
                placeholder={t('filters.valuePlaceholder')}
                value={customValue}
                onChange={(event) => setCustomValue(event.target.value)}
              />
              <datalist id="explorer-filter-keys">
                {facets.customKeys.map((key) => (
                  <option key={key} value={key} />
                ))}
              </datalist>
            </div>
          </div>
          {activeCount > 0 ? (
            <button
              type="button"
              className="pyr-btn pyr-btn--ghost pyr-btn--sm papyrion-filterbar__clear"
              onClick={clearAll}
            >
              <X size={12} strokeWidth={1.6} /> {t('filters.clear')}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

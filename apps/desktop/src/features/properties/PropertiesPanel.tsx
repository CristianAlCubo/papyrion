import { useCallback, useEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { AlertTriangle, Plus } from 'lucide-react';
import type { FrontmatterPatch, FrontmatterValue, MetadataFacets } from '@papyrion/shared';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { getTransport } from '../../lib/transport';
import { TagInput } from './TagInput';
import { CustomPropertyRow } from './CustomPropertyRow';
import { useI18n } from '../../i18n/useI18n';

const STATUS_PRESETS = ['draft', 'in-progress', 'review', 'published', 'archived'];
const EMPTY_FACETS: MetadataFacets = { tags: [], statuses: [], customKeys: [] };

type AddPropertyType = 'string' | 'number' | 'boolean' | 'array' | 'object';

function isoDatePart(value: string | undefined): string {
  if (!value) return '';
  return value.length >= 10 ? value.slice(0, 10) : value;
}

function parseAddedProperty(type: AddPropertyType, raw: string): FrontmatterValue {
  switch (type) {
    case 'number': {
      const parsed = Number(raw);
      if (raw.trim() === '' || Number.isNaN(parsed)) throw new Error('Enter a valid number');
      return parsed;
    }
    case 'boolean':
      return raw.trim().toLowerCase() === 'true';
    case 'array':
    case 'object':
      return JSON.parse(raw) as FrontmatterValue;
    case 'string':
    default:
      return raw;
  }
}

export function PropertiesPanel() {
  const { t } = useI18n();
  const projectId = useDocumentStore((s) => s.projectId);
  const path = useDocumentStore((s) => s.path);
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const metadata = useDocumentStore((s) => s.metadata);
  const applyFrontmatterPatch = useDocumentStore((s) => s.applyFrontmatterPatch);

  const [titleDraft, setTitleDraft] = useState(metadata.title ?? '');
  const [descriptionDraft, setDescriptionDraft] = useState(metadata.description ?? '');
  const [statusDraft, setStatusDraft] = useState(metadata.status ?? '');
  const [facets, setFacets] = useState<MetadataFacets>(EMPTY_FACETS);
  const [addOpen, setAddOpen] = useState(false);
  const [addKey, setAddKey] = useState('');
  const [addType, setAddType] = useState<AddPropertyType>('string');
  const [addValue, setAddValue] = useState('');
  const [addError, setAddError] = useState<string | null>(null);

  const titleFocused = useRef(false);
  const descriptionFocused = useRef(false);
  const statusFocused = useRef(false);
  const patchQueue = useRef<Promise<void>>(Promise.resolve());

  const parseError = metadata.parseError;
  const disabled = Boolean(parseError);

  useEffect(() => {
    if (!titleFocused.current) setTitleDraft(metadata.title ?? '');
  }, [metadata.title]);
  useEffect(() => {
    if (!descriptionFocused.current) setDescriptionDraft(metadata.description ?? '');
  }, [metadata.description]);
  useEffect(() => {
    if (!statusFocused.current) setStatusDraft(metadata.status ?? '');
  }, [metadata.status]);

  useEffect(() => {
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
  }, [projectId, path]);

  const commitPatch = useCallback(
    (patch: FrontmatterPatch) => {
      const run = async () => {
        await useDocumentStore.getState().applyFrontmatterPatch(patch);
      };
      patchQueue.current = patchQueue.current.then(run, run);
    },
    [],
  );

  const setField = useCallback(
    (key: string, value: FrontmatterValue) => {
      if (disabled) return;
      commitPatch({ set: [[key, value]], remove: [] });
    },
    [commitPatch, disabled],
  );

  const removeField = useCallback(
    (key: string) => {
      if (disabled) return;
      commitPatch({ set: [], remove: [key] });
    },
    [commitPatch, disabled],
  );

  if (!activeDocument) {
    return (
      <div className="pyr-props-empty">
        <p>{t('props.empty')}</p>
      </div>
    );
  }

  const handleAddTag = (tag: string) => {
    if (disabled) return;
    const next = [...metadata.tags, tag];
    setField('tags', next);
  };

  const handleRemoveTag = (tag: string) => {
    if (disabled) return;
    const next = metadata.tags.filter((item) => item !== tag);
    setField('tags', next);
  };

  const handleAddProperty = (event?: FormEvent) => {
    event?.preventDefault();
    if (disabled) return;
    const key = addKey.trim();
    if (!key) {
      setAddError(t('props.keyRequired'));
      return;
    }
    const exists = metadata.customFields.some(([existing]) => existing === key);
    if (exists) {
      setAddError(t('props.keyExists'));
      return;
    }
    try {
      const parsed = parseAddedProperty(addType, addValue);
      setField(key, parsed);
      setAddKey('');
      setAddValue('');
      setAddType('string');
      setAddError(null);
      setAddOpen(false);
    } catch (error) {
      setAddError(error instanceof Error ? error.message : t('props.invalidValue'));
    }
  };

  const statusSuggestions = Array.from(new Set([...STATUS_PRESETS, ...facets.statuses]));

  return (
    <div className="pyr-props">
      {parseError ? (
        <div className="pyr-props__warning" role="alert">
          <AlertTriangle size={15} strokeWidth={1.6} />
          <span>{t('docHeader.parseError')}</span>
        </div>
      ) : null}

      <fieldset className="pyr-props__fieldset" disabled={disabled}>
        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="prop-title">
            {t('props.title')}
          </label>
          <input
            id="prop-title"
            className="pyr-input"
            value={titleDraft}
            disabled={disabled}
            onFocus={() => {
              titleFocused.current = true;
            }}
            onBlur={() => {
              titleFocused.current = false;
            }}
            onChange={(event) => {
              const value = event.target.value;
              setTitleDraft(value);
              setField('title', value);
            }}
          />
        </div>

        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="prop-description">
            {t('props.description')}
          </label>
          <textarea
            id="prop-description"
            className="pyr-input pyr-props__textarea"
            rows={3}
            value={descriptionDraft}
            disabled={disabled}
            onFocus={() => {
              descriptionFocused.current = true;
            }}
            onBlur={() => {
              descriptionFocused.current = false;
            }}
            onChange={(event) => {
              const value = event.target.value;
              setDescriptionDraft(value);
              setField('description', value);
            }}
          />
        </div>

        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="prop-status">
            {t('props.status')}
          </label>
          <input
            id="prop-status"
            className="pyr-input"
            list="pyr-status-presets"
            value={statusDraft}
            placeholder={t('props.statusPlaceholder')}
            disabled={disabled}
            onFocus={() => {
              statusFocused.current = true;
            }}
            onBlur={() => {
              statusFocused.current = false;
            }}
            onChange={(event) => {
              const value = event.target.value;
              setStatusDraft(value);
              if (value.trim().length === 0) {
                removeField('status');
              } else {
                setField('status', value);
              }
            }}
          />
          <datalist id="pyr-status-presets">
            {statusSuggestions.map((preset) => (
              <option key={preset} value={preset} />
            ))}
          </datalist>
        </div>

        <div className="pyr-field">
          <span className="pyr-field__label">{t('props.tags')}</span>
          <TagInput
            tags={metadata.tags}
            suggestions={facets.tags}
            disabled={disabled}
            onAdd={handleAddTag}
            onRemove={handleRemoveTag}
          />
        </div>

        <div className="pyr-props__dates">
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="prop-created">
              {t('props.created')}
            </label>
            <input
              id="prop-created"
              type="date"
              className="pyr-input"
              value={isoDatePart(metadata.created)}
              disabled={disabled}
              onChange={(event) => {
                const value = event.target.value;
                if (!value) removeField('created');
                else setField('created', value);
              }}
            />
          </div>
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="prop-updated">
              {t('props.updated')}
            </label>
            <input
              id="prop-updated"
              type="date"
              className="pyr-input"
              value={isoDatePart(metadata.updated)}
              disabled={disabled}
              onChange={(event) => {
                const value = event.target.value;
                if (!value) removeField('updated');
                else setField('updated', value);
              }}
            />
          </div>
        </div>

        <div className="pyr-props__section">
          <div className="pyr-props__section-header">
            <span className="pyr-props__section-title">{t('props.customProperties')}</span>
            <button
              type="button"
              className="pyr-btn pyr-btn--ghost pyr-btn--sm"
              disabled={disabled}
              onClick={() => setAddOpen((open) => !open)}
            >
              <Plus size={13} strokeWidth={1.6} /> {t('props.addProperty')}
            </button>
          </div>

          {addOpen ? (
            <form className="pyr-prop-add" onSubmit={(event) => handleAddProperty(event)}>
              <input
                className="pyr-input"
                aria-label={t('props.newKeyLabel')}
                placeholder={t('props.newKeyPlaceholder')}
                value={addKey}
                disabled={disabled}
                onChange={(event) => setAddKey(event.target.value)}
              />
              <select
                className="pyr-select"
                aria-label={t('props.newTypeLabel')}
                value={addType}
                disabled={disabled}
                onChange={(event) => setAddType(event.target.value as AddPropertyType)}
              >
                <option value="string">string</option>
                <option value="number">number</option>
                <option value="boolean">boolean</option>
                <option value="array">array</option>
                <option value="object">object</option>
              </select>
              {addType === 'boolean' ? (
                <select
                  className="pyr-select"
                  aria-label={t('props.newValueLabel')}
                  value={addValue || 'false'}
                  disabled={disabled}
                  onChange={(event) => setAddValue(event.target.value)}
                >
                  <option value="true">true</option>
                  <option value="false">false</option>
                </select>
              ) : (
                <input
                  className="pyr-input"
                  aria-label={t('props.newValueLabel')}
                  placeholder={
                    addType === 'array'
                      ? '["a", "b"]'
                      : addType === 'object'
                        ? '{"k": "v"}'
                        : 'value'
                  }
                  value={addValue}
                  disabled={disabled}
                  onChange={(event) => setAddValue(event.target.value)}
                />
              )}
              <button
                type="submit"
                className="pyr-btn pyr-btn--primary pyr-btn--sm"
                disabled={disabled}
              >
                {t('props.add')}
              </button>
              {addError ? <p className="pyr-field__error">{addError}</p> : null}
            </form>
          ) : null}

          {metadata.customFields.length === 0 ? (
            <p className="pyr-props__empty">{t('props.noCustom')}</p>
          ) : (
            <div className="pyr-prop-list">
              {metadata.customFields.map(([key, value]) => (
                <CustomPropertyRow
                  key={key}
                  propertyKey={key}
                  value={value}
                  disabled={disabled}
                  onSet={setField}
                  onRemove={removeField}
                />
              ))}
            </div>
          )}
        </div>
      </fieldset>
    </div>
  );
}

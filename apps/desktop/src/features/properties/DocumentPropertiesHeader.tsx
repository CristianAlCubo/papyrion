import { useCallback, useEffect, useRef, useState } from 'react';
import { AlertTriangle, CalendarDays, CircleDot, FileCode2, Tags } from 'lucide-react';
import type { FrontmatterPatch, FrontmatterValue } from '@papyrion/shared';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { baseName, fileStem } from '../../lib/pathUtils';
import { TagInput } from './TagInput';
import { CustomPropertyRow } from './CustomPropertyRow';
import { useI18n } from '../../i18n/useI18n';

const STATUS_PRESETS = ['draft', 'in-progress', 'review', 'published', 'archived'];

export interface DocumentPropertiesHeaderProps {
  /** Show even when the document has no frontmatter fields yet. */
  force?: boolean;
  /** Called when the user wants to edit the raw YAML frontmatter. */
  onEditYaml?: () => void;
}

function isoDatePart(value: string | undefined): string {
  if (!value) return '';
  return value.length >= 10 ? value.slice(0, 10) : value;
}

function hasAnyMetadata(metadata: {
  title?: string;
  description?: string;
  created?: string;
  updated?: string;
  status?: string;
  tags: string[];
  customFields: Array<[string, FrontmatterValue]>;
  parseError?: string;
}): boolean {
  return Boolean(
    metadata.title ||
      metadata.description ||
      metadata.created ||
      metadata.updated ||
      metadata.status ||
      metadata.parseError ||
      metadata.tags.length > 0 ||
      metadata.customFields.length > 0,
  );
}

/**
 * Obsidian-like document properties header displayed at the top of a note in
 * Reading Mode and as an inline widget in Editing Mode (Live Preview).
 *
 * All edits build minimal `FrontmatterPatch` objects so unknown YAML keys,
 * ordering and body bytes are preserved by Rust.
 */
export function DocumentPropertiesHeader({
  force = false,
  onEditYaml,
}: DocumentPropertiesHeaderProps) {
  const { t } = useI18n();
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const path = useDocumentStore((s) => s.path);
  const metadata = useDocumentStore((s) => s.metadata);
  const applyFrontmatterPatch = useDocumentStore((s) => s.applyFrontmatterPatch);

  const [titleDraft, setTitleDraft] = useState(metadata.title ?? '');
  const [descriptionDraft, setDescriptionDraft] = useState(metadata.description ?? '');
  const titleFocused = useRef(false);
  const descriptionFocused = useRef(false);
  const patchQueue = useRef<Promise<void>>(Promise.resolve());

  const parseError = metadata.parseError;
  const disabled = Boolean(parseError);

  useEffect(() => {
    if (!titleFocused.current) setTitleDraft(metadata.title ?? '');
  }, [metadata.title]);
  useEffect(() => {
    if (!descriptionFocused.current) setDescriptionDraft(metadata.description ?? '');
  }, [metadata.description]);

  const commitPatch = useCallback((patch: FrontmatterPatch) => {
    const run = async () => {
      await useDocumentStore.getState().applyFrontmatterPatch(patch);
    };
    patchQueue.current = patchQueue.current.then(run, run);
  }, []);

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

  if (!activeDocument) return null;
  if (!force && !hasAnyMetadata(metadata)) return null;

  const fallbackTitle = path ? fileStem(path) : t('docHeader.titlePlaceholder');
  const statusValue = metadata.status ?? '';
  const statusOptions = Array.from(
    new Set([...STATUS_PRESETS, ...(statusValue ? [statusValue] : [])]),
  );

  const commitTitle = () => {
    if (disabled) return;
    const next = titleDraft.trim();
    if (next === (metadata.title ?? '')) return;
    if (next.length === 0) removeField('title');
    else setField('title', next);
  };

  const commitDescription = () => {
    if (disabled) return;
    const next = descriptionDraft;
    if (next === (metadata.description ?? '')) return;
    if (next.trim().length === 0) removeField('description');
    else setField('description', next);
  };

  const handleAddTag = (tag: string) => {
    if (disabled) return;
    setField('tags', [...metadata.tags, tag]);
  };

  const handleRemoveTag = (tag: string) => {
    if (disabled) return;
    setField(
      'tags',
      metadata.tags.filter((item) => item !== tag),
    );
  };

  const handleSetCustom = (key: string, value: FrontmatterValue) => {
    setField(key, value);
  };

  return (
    <section
      className="pyr-doc-header"
      aria-label={t('docHeader.aria')}
      data-testid="document-properties-header"
    >
      <div className="pyr-doc-header__title-row">
        <input
          className="pyr-doc-header__title"
          aria-label={t('docHeader.title')}
          placeholder={fallbackTitle}
          value={titleDraft}
          disabled={disabled}
          onFocus={() => {
            titleFocused.current = true;
          }}
          onBlur={() => {
            titleFocused.current = false;
            commitTitle();
          }}
          onChange={(event) => setTitleDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              event.currentTarget.blur();
            } else if (event.key === 'Escape') {
              setTitleDraft(metadata.title ?? '');
              titleFocused.current = false;
              event.currentTarget.blur();
            }
          }}
        />
        {onEditYaml ? (
          <button
            type="button"
            className="pyr-doc-header__yaml-btn"
            title={t('docHeader.yamlTitle')}
            onClick={onEditYaml}
          >
            <FileCode2 size={13} strokeWidth={1.6} />
            <span>{t('docHeader.yaml')}</span>
          </button>
        ) : null}
      </div>

      {parseError ? (
        <div className="pyr-doc-header__error" role="alert">
          <AlertTriangle size={14} strokeWidth={1.6} />
          <span>{t('docHeader.parseError')}</span>
        </div>
      ) : null}

      <div className="pyr-doc-header__rows">
        <div className="pyr-doc-prop">
          <span className="pyr-doc-prop__key">
            <CalendarDays size={13} strokeWidth={1.6} />
            <span>created</span>
          </span>
          <input
            className="pyr-doc-prop__date"
            aria-label={t('docHeader.createdDate')}
            type="date"
            value={isoDatePart(metadata.created)}
            disabled={disabled}
            onChange={(event) => {
              const value = event.target.value;
              if (!value) removeField('created');
              else setField('created', value);
            }}
          />
        </div>

        <div className="pyr-doc-prop">
          <span className="pyr-doc-prop__key">
            <CalendarDays size={13} strokeWidth={1.6} />
            <span>updated</span>
          </span>
          <input
            className="pyr-doc-prop__date"
            aria-label={t('docHeader.updatedDate')}
            type="date"
            value={isoDatePart(metadata.updated)}
            disabled={disabled}
            onChange={(event) => {
              const value = event.target.value;
              if (!value) removeField('updated');
              else setField('updated', value);
            }}
          />
        </div>

        <div className="pyr-doc-prop">
          <span className="pyr-doc-prop__key">
            <CircleDot size={13} strokeWidth={1.6} />
            <span>status</span>
          </span>
          <span className="pyr-doc-status" data-status={statusValue || 'none'}>
            <select
              className="pyr-doc-prop__status"
              aria-label={t('docHeader.statusLabel')}
              value={statusValue}
              disabled={disabled}
              onChange={(event) => {
                const value = event.target.value;
                if (!value) removeField('status');
                else setField('status', value);
              }}
            >
              <option value="">{t('docHeader.noStatus')}</option>
              {statusOptions.map((status) => (
                <option key={status} value={status}>
                  {status}
                </option>
              ))}
            </select>
          </span>
        </div>

        <div className="pyr-doc-prop pyr-doc-prop--tags">
          <span className="pyr-doc-prop__key">
            <Tags size={13} strokeWidth={1.6} />
            <span>tags</span>
          </span>
          <div className="pyr-doc-header__tags">
            <TagInput
              tags={metadata.tags}
              disabled={disabled}
              onAdd={handleAddTag}
              onRemove={handleRemoveTag}
            />
          </div>
        </div>
      </div>

      {metadata.description !== undefined ||
      metadata.customFields.length > 0 ||
      descriptionDraft.length > 0 ? (
        <details className="pyr-doc-header__details">
          <summary>{t('docHeader.more')}</summary>
          <div className="pyr-doc-header__detail-body">
            <div className="pyr-field">
              <label className="pyr-field__label" htmlFor="doc-header-description">
                {t('docHeader.description')}
              </label>
              <textarea
                id="doc-header-description"
                className="pyr-input pyr-doc-header__description"
                aria-label={t('docHeader.descriptionLabel')}
                rows={2}
                placeholder={t('docHeader.descriptionPlaceholder')}
                value={descriptionDraft}
                disabled={disabled}
                onFocus={() => {
                  descriptionFocused.current = true;
                }}
                onBlur={() => {
                  descriptionFocused.current = false;
                  commitDescription();
                }}
                onChange={(event) => setDescriptionDraft(event.target.value)}
              />
            </div>
            {metadata.customFields.map(([key, value]) => (
              <CustomPropertyRow
                key={key}
                propertyKey={key}
                value={value}
                disabled={disabled}
                onSet={handleSetCustom}
                onRemove={removeField}
              />
            ))}
          </div>
        </details>
      ) : null}
    </section>
  );
}

/** Helper for the note title fallback when displaying breadcrumbs/headers. */
export function documentDisplayTitle(title: string | undefined, docPath: string | null): string {
  if (title && title.trim().length > 0) return title.trim();
  if (!docPath) return 'Untitled';
  return baseName(docPath);
}

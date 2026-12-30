import { useEffect, useState } from 'react';
import { Trash2 } from 'lucide-react';
import type { FrontmatterValue } from '@papyrion/shared';
import { useI18n } from '../../i18n/useI18n';

export interface CustomPropertyRowProps {
  propertyKey: string;
  value: FrontmatterValue;
  disabled?: boolean;
  onSet: (key: string, value: FrontmatterValue) => void;
  onRemove: (key: string) => void;
}

function valueTypeLabel(value: FrontmatterValue): string {
  if (value === null) return 'null';
  if (Array.isArray(value)) return 'array';
  return typeof value;
}

function JsonPropertyEditor({
  propertyKey,
  value,
  disabled,
  onSet,
}: {
  propertyKey: string;
  value: FrontmatterValue;
  disabled: boolean;
  onSet: (key: string, value: FrontmatterValue) => void;
}) {
  const { t } = useI18n();
  const [draft, setDraft] = useState(() => JSON.stringify(value, null, 2));
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setDraft(JSON.stringify(value, null, 2));
    setError(null);
  }, [value]);

  const apply = () => {
    try {
      const parsed = JSON.parse(draft) as FrontmatterValue;
      setError(null);
      onSet(propertyKey, parsed);
    } catch {
      setError(t('props.invalidJson'));
    }
  };

  return (
    <div className="pyr-prop-json">
      <textarea
        className="pyr-input pyr-prop-json__input"
        aria-label={t('props.jsonValue', { property: propertyKey })}
        rows={3}
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.target.value)}
      />
      <div className="pyr-prop-json__actions">
        <button
          type="button"
          className="pyr-btn pyr-btn--secondary pyr-btn--sm"
          aria-label={`Apply ${propertyKey}`}
          disabled={disabled}
          onClick={apply}
        >
          {t('props.applyJsonButton')}
        </button>
        {error ? <span className="pyr-field__error">{error}</span> : null}
      </div>
    </div>
  );
}

function ScalarPropertyEditor({
  propertyKey,
  value,
  disabled,
  onSet,
}: {
  propertyKey: string;
  value: FrontmatterValue;
  disabled: boolean;
  onSet: (key: string, value: FrontmatterValue) => void;
}) {
  const { t } = useI18n();
  const initial = value === null ? '' : String(value);
  const [draft, setDraft] = useState(initial);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setDraft(value === null ? '' : String(value));
    setError(null);
  }, [value]);

  if (typeof value === 'boolean') {
    return (
      <label className="pyr-checkbox-row pyr-prop-row__bool">
        <input
          type="checkbox"
          aria-label={`${propertyKey} value`}
          checked={value}
          disabled={disabled}
          onChange={(event) => onSet(propertyKey, event.target.checked)}
        />
        <span>{value ? 'true' : 'false'}</span>
      </label>
    );
  }

  const commit = () => {
    if (typeof value === 'number') {
      const parsed = Number(draft);
      if (draft.trim() === '' || Number.isNaN(parsed)) {
        setError(t('props.enterValidNumber'));
        return;
      }
      setError(null);
      onSet(propertyKey, parsed);
    } else {
      setError(null);
      onSet(propertyKey, draft);
    }
  };

  return (
    <div className="pyr-prop-scalar">
      <input
        className={`pyr-input${error ? ' pyr-input--invalid' : ''}`}
        aria-label={`${propertyKey} value`}
        type={typeof value === 'number' ? 'number' : 'text'}
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === 'Enter') {
            event.preventDefault();
            commit();
          }
        }}
      />
      {error ? <span className="pyr-field__error">{error}</span> : null}
    </div>
  );
}

export function CustomPropertyRow({
  propertyKey,
  value,
  disabled = false,
  onSet,
  onRemove,
}: CustomPropertyRowProps) {
  const { t } = useI18n();
  const isJson = typeof value === 'object' && value !== null;

  return (
    <div className="pyr-prop-row" data-property={propertyKey}>
      <div className="pyr-prop-row__header">
        <span className="pyr-prop-row__key">{propertyKey}</span>
        <span className="pyr-prop-row__type">{valueTypeLabel(value)}</span>
        <button
          type="button"
          className="pyr-prop-row__delete"
          aria-label={t('props.deleteProperty', { property: propertyKey })}
          title={t('props.removeProperty', { property: propertyKey })}
          disabled={disabled}
          onClick={() => onRemove(propertyKey)}
        >
          <Trash2 size={13} strokeWidth={1.6} />
        </button>
      </div>
      {isJson ? (
        <JsonPropertyEditor
          propertyKey={propertyKey}
          value={value}
          disabled={disabled}
          onSet={onSet}
        />
      ) : (
        <ScalarPropertyEditor
          propertyKey={propertyKey}
          value={value}
          disabled={disabled}
          onSet={onSet}
        />
      )}
    </div>
  );
}

import { useId, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { X } from 'lucide-react';
import { useI18n } from '../../i18n/useI18n';

export interface TagInputProps {
  tags: string[];
  suggestions?: string[];
  disabled?: boolean;
  onAdd: (tag: string) => void;
  onRemove: (tag: string) => void;
}

export function TagInput({
  tags,
  suggestions = [],
  disabled = false,
  onAdd,
  onRemove,
}: TagInputProps) {
  const { t } = useI18n();
  const [draft, setDraft] = useState('');
  const listId = useId();

  const commitDraft = (raw: string) => {
    const pieces = raw.split(',');
    for (const piece of pieces) {
      const tag = piece.trim();
      if (!tag) continue;
      const exists = tags.some((existing) => existing.toLowerCase() === tag.toLowerCase());
      if (!exists) onAdd(tag);
    }
    setDraft('');
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter' || event.key === ',') {
      event.preventDefault();
      commitDraft(draft);
    } else if (event.key === 'Backspace' && draft.length === 0 && tags.length > 0) {
      const last = tags[tags.length - 1];
      if (last) onRemove(last);
    }
  };

  return (
    <div className="pyr-tag-input">
      <div className="pyr-tag-input__chips">
        {tags.map((tag) => (
          <span className="pyr-tag-chip" key={tag}>
            <span>{tag}</span>
            <button
              type="button"
              className="pyr-tag-chip__remove"
              aria-label={t('props.removeTag', { tag })}
              disabled={disabled}
              onClick={() => onRemove(tag)}
            >
              <X size={11} strokeWidth={1.8} />
            </button>
          </span>
        ))}
      </div>
      <input
        className="pyr-input pyr-tag-input__field"
        aria-label={t('props.addTag')}
        placeholder={t('props.addTagPlaceholder')}
        value={draft}
        list={`${listId}-tags`}
        disabled={disabled}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={handleKeyDown}
        onBlur={() => {
          if (draft.trim().length > 0) commitDraft(draft);
        }}
      />
      {suggestions.length > 0 ? (
        <datalist id={`${listId}-tags`}>
          {suggestions.map((suggestion) => (
            <option key={suggestion} value={suggestion} />
          ))}
        </datalist>
      ) : null}
    </div>
  );
}

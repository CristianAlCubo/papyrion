import { useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { FileText, Folder, PenTool } from 'lucide-react';
import { Input } from '@papyrion/ui';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import type { CreateDraft, CreateEntryKind } from '../../stores/useWorkspaceStore';
import { useI18n } from '../../i18n/useI18n';
import type { TranslationKey } from '../../i18n';

const LABELS: Record<CreateEntryKind, TranslationKey> = {
  note: 'entry.noteTitleInput',
  board: 'entry.boardNameInput',
  folder: 'entry.folderNameInput',
};

const ICONS = { note: FileText, board: PenTool, folder: Folder };

export interface CreateEntryRowProps {
  draft: CreateDraft;
  depth: number;
}

/** Inline explorer input that names a new note, board or folder in place. */
export function CreateEntryRow({ draft, depth }: CreateEntryRowProps) {
  const { t } = useI18n();
  const submitDraft = useWorkspaceStore((s) => s.submitDraft);
  const cancelDraft = useWorkspaceStore((s) => s.cancelDraft);
  const [value, setValue] = useState('');
  const [failed, setFailed] = useState(false);
  // Guards against the blur that follows Enter/Escape submitting twice.
  const settled = useRef(false);

  const cancel = () => {
    settled.current = true;
    cancelDraft(draft);
  };

  const submit = async () => {
    if (settled.current) return;
    if (!value.trim()) {
      cancel();
      return;
    }
    settled.current = true;
    const ok = await submitDraft(draft, value);
    if (!ok) {
      settled.current = false;
      setFailed(true);
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      void submit();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      cancel();
    }
  };

  const Icon = ICONS[draft.kind];
  const label = t(LABELS[draft.kind]);

  return (
    <li role="none" className="pyr-tree-item">
      <div
        className="pyr-tree-row pyr-tree-row--draft"
        style={{ paddingLeft: `${8 + depth * 14}px` }}
      >
        <span className="pyr-tree-row__toggle pyr-tree-row__toggle--spacer" aria-hidden="true" />
        <span className="pyr-tree-row__icon">
          <Icon size={15} strokeWidth={1.6} />
        </span>
        <Input
          className="pyr-tree-row__input"
          value={value}
          autoFocus
          aria-label={label}
          placeholder={label}
          invalid={failed}
          onChange={(event) => {
            setValue(event.target.value);
            setFailed(false);
          }}
          onKeyDown={onKeyDown}
          onBlur={() => {
            // Switching to another window must not create the entry.
            if (document.hasFocus()) void submit();
          }}
        />
      </div>
    </li>
  );
}

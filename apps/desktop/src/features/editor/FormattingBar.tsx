import type { RefObject } from 'react';
import {
  Bold,
  CheckSquare,
  Code,
  Heading1,
  Heading2,
  Heading3,
  ImagePlus,
  Italic,
  Link,
  Sigma,
  SquareCode,
} from 'lucide-react';
import { useToastStore } from '../../stores/useToastStore';
import { handleInsertMediaClick } from './mediaInsert';
import {
  insertCodeBlock,
  insertLink,
  insertMathBlock,
  setHeading,
  toggleBold,
  toggleChecklist,
  toggleInlineCode,
  toggleItalic,
} from './CodeMirrorEditor';
import type { CodeMirrorEditorHandle } from './CodeMirrorEditor';
import { useI18n } from '../../i18n/useI18n';

export interface FormattingBarProps {
  editorRef: RefObject<CodeMirrorEditorHandle | null>;
  disabled?: boolean;
}

interface ToolbarAction {
  label: string;
  title: string;
  icon: JSX.Element;
  run: (view: NonNullable<ReturnType<CodeMirrorEditorHandle['getView']>>) => boolean;
}

export function FormattingBar({ editorRef, disabled = false }: FormattingBarProps) {
  const { t } = useI18n();
  const runAction = (action: (view: NonNullable<ReturnType<CodeMirrorEditorHandle['getView']>>) => boolean) => {
    const view = editorRef.current?.getView();
    if (!view) return;
    action(view);
    view.focus();
  };

  const groups: ToolbarAction[][] = [
    [
      { label: t('formatting.bold'), title: t('formatting.boldTitle'), icon: <Bold size={15} strokeWidth={1.6} />, run: toggleBold },
      { label: t('formatting.italic'), title: t('formatting.italicTitle'), icon: <Italic size={15} strokeWidth={1.6} />, run: toggleItalic },
      { label: t('formatting.inlineCode'), title: t('formatting.inlineCodeTitle'), icon: <Code size={15} strokeWidth={1.6} />, run: toggleInlineCode },
      { label: t('formatting.link'), title: t('formatting.linkTitle'), icon: <Link size={15} strokeWidth={1.6} />, run: insertLink },
    ],
    [
      { label: t('formatting.heading1'), title: t('formatting.heading1'), icon: <Heading1 size={15} strokeWidth={1.6} />, run: (view) => setHeading(view, 1) },
      { label: t('formatting.heading2'), title: t('formatting.heading2'), icon: <Heading2 size={15} strokeWidth={1.6} />, run: (view) => setHeading(view, 2) },
      { label: t('formatting.heading3'), title: t('formatting.heading3'), icon: <Heading3 size={15} strokeWidth={1.6} />, run: (view) => setHeading(view, 3) },
    ],
    [
      { label: t('formatting.checklist'), title: t('formatting.checklistTitle'), icon: <CheckSquare size={15} strokeWidth={1.6} />, run: toggleChecklist },
      { label: t('formatting.codeBlock'), title: t('formatting.codeBlockTitle'), icon: <SquareCode size={15} strokeWidth={1.6} />, run: insertCodeBlock },
      { label: t('formatting.mathBlock'), title: t('formatting.mathBlockTitle'), icon: <Sigma size={15} strokeWidth={1.6} />, run: insertMathBlock },
      {
        label: t('formatting.insertMedia'),
        title: t('formatting.insertMediaTitle'),
        icon: <ImagePlus size={15} strokeWidth={1.6} />,
        run: (view) => {
          void handleInsertMediaClick(view, (message) => {
            useToastStore.getState().showToast(message, 'error');
          });
          return true;
        },
      },
    ],
  ];

  return (
    <div className="papyrion-formatting-bar" role="toolbar" aria-label={t('formatting.toolbar')}>
      {groups.map((group, groupIndex) => (
        <div className="papyrion-formatting-bar__group" key={groupIndex}>
          {group.map((action) => (
            <button
              key={action.label}
              type="button"
              className="papyrion-format-btn"
              title={action.title}
              aria-label={action.label}
              disabled={disabled}
              onClick={() => runAction(action.run)}
            >
              {action.icon}
            </button>
          ))}
        </div>
      ))}
    </div>
  );
}

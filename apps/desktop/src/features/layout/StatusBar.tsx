import { Minus, Plus } from 'lucide-react';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useRecoveryStore } from '../../stores/useRecoveryStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useI18n } from '../../i18n/useI18n';
import { SyncStatusBar } from '../sync/SyncStatusBar';

function countWords(text: string): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  return trimmed.split(/\s+/).length;
}

export function StatusBar() {
  const { t } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const selectedPath = useWorkspaceStore((s) => s.selectedPath);
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const bodyContent = useDocumentStore((s) => s.bodyContent);
  const recoveryEntries = useRecoveryStore((s) => s.entries);
  const openRecovery = useRecoveryStore((s) => s.openModal);
  const noteZoom = usePreferencesStore((s) => s.settings.noteZoom ?? 1);
  const zoomIn = usePreferencesStore((s) => s.zoomIn);
  const zoomOut = usePreferencesStore((s) => s.zoomOut);
  const resetZoom = usePreferencesStore((s) => s.resetZoom);

  const selectedIsBoard = Boolean(selectedPath && selectedPath.endsWith('.excalidraw'));
  const hasNote = Boolean(activeDocument) && !selectedIsBoard;

  return (
    <footer className="papyrion-statusbar" aria-label={t('status.label')}>
      <SyncStatusBar />
      <span className="papyrion-statusbar__sep">·</span>
      {selectedIsBoard ? (
        <span>{t('status.whiteboard', { path: selectedPath ?? '' })}</span>
      ) : activeDocument ? (
        <span>
          {t('status.wordsChars', {
            words: countWords(bodyContent).toLocaleString(),
            chars: bodyContent.length.toLocaleString(),
          })}
        </span>
      ) : (
        <span>{t('status.noDocument')}</span>
      )}
      <span className="papyrion-statusbar__spacer" />
      {hasNote ? (
        <div className="papyrion-zoom" role="group" aria-label={t('zoom.label')} data-testid="note-zoom">
          <button
            type="button"
            className="papyrion-zoom__btn"
            aria-label={t('zoom.out')}
            title={`${t('zoom.out')} (Ctrl/Cmd+-)`}
            onClick={() => void zoomOut()}
          >
            <Minus size={12} strokeWidth={1.8} />
          </button>
          <button
            type="button"
            className="papyrion-zoom__value"
            aria-label={t('zoom.reset')}
            title={t('zoom.reset')}
            onClick={() => void resetZoom()}
          >
            {t('zoom.percent', { percent: Math.round(noteZoom * 100) })}
          </button>
          <button
            type="button"
            className="papyrion-zoom__btn"
            aria-label={t('zoom.in')}
            title={`${t('zoom.in')} (Ctrl/Cmd+=)`}
            onClick={() => void zoomIn()}
          >
            <Plus size={12} strokeWidth={1.8} />
          </button>
        </div>
      ) : null}
      {activeProject && hasNote ? <span className="papyrion-statusbar__sep">·</span> : null}
      {recoveryEntries.length > 0 ? (
        <button
          type="button"
          className="papyrion-recovery-badge"
          title={t('status.reviewRecovery')}
          onClick={openRecovery}
        >
          {recoveryEntries.length === 1
            ? t('status.recoverableOne', { count: recoveryEntries.length })
            : t('status.recoverableMany', { count: recoveryEntries.length })}
        </button>
      ) : null}
    </footer>
  );
}

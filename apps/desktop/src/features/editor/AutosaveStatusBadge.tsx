import { AlertTriangle, Check, Loader2 } from 'lucide-react';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useI18n } from '../../i18n/useI18n';

const STATUS_CLASS: Record<string, string> = {
  saved: 'pyr-autosave--saved',
  unsaved: 'pyr-autosave--unsaved',
  saving: 'pyr-autosave--saving',
  error: 'pyr-autosave--error',
};

export function AutosaveStatusBadge() {
  const { t } = useI18n();
  const hasDocument = useDocumentStore((s) => s.activeDocument !== null);
  const saveStatus = useDocumentStore((s) => s.saveStatus);
  const lastError = useDocumentStore((s) => s.lastError);
  const retrySave = useDocumentStore((s) => s.retrySave);

  if (!hasDocument) return null;

  const label = t(`autosave.${saveStatus}` as const);
  const statusClass = STATUS_CLASS[saveStatus] ?? 'pyr-autosave--saved';

  return (
    <div
      className={`pyr-autosave ${statusClass}`}
      data-status={saveStatus}
      title={saveStatus === 'error' && lastError ? lastError : undefined}
      role="status"
      aria-live="polite"
    >
      <span className="pyr-autosave__icon" aria-hidden="true">
        {saveStatus === 'saved' ? <Check size={13} strokeWidth={1.8} /> : null}
        {saveStatus === 'unsaved' ? <span className="pyr-autosave__dot" /> : null}
        {saveStatus === 'saving' ? <Loader2 size={13} strokeWidth={1.8} className="pyr-spin" /> : null}
        {saveStatus === 'error' ? <AlertTriangle size={13} strokeWidth={1.8} /> : null}
      </span>
      <span className="pyr-autosave__label">{label}</span>
      {saveStatus === 'error' ? (
        <button
          type="button"
          className="pyr-autosave__retry"
          onClick={() => {
            void retrySave();
          }}
        >
          {t('autosave.retry')}
        </button>
      ) : null}
    </div>
  );
}

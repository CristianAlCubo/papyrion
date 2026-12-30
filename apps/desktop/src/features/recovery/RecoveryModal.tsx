import { useEffect, useMemo, useState } from 'react';
import { AlertTriangle, ArchiveRestore, Copy, FileCheck2 } from 'lucide-react';
import { Badge, Button, Modal } from '@papyrion/ui';
import type { RecoveryEntry, RecoveryResolution } from '@papyrion/shared';
import { useRecoveryStore } from '../../stores/useRecoveryStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { errorMessage } from '../../lib/transport';
import { DiffViewer } from './DiffViewer';
import { useI18n } from '../../i18n/useI18n';


function formatTimestamp(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString();
}


export function RecoveryModal() {
  const { t } = useI18n();
  const projectId = useRecoveryStore((s) => s.projectId);
  const entries = useRecoveryStore((s) => s.entries);
  const modalOpen = useRecoveryStore((s) => s.modalOpen);
  const closeModal = useRecoveryStore((s) => s.closeModal);
  const resolveEntry = useRecoveryStore((s) => s.resolveEntry);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    if (entries.length === 0) {
      setSelectedId(null);
      return;
    }
    if (!selectedId || !entries.some((entry) => entry.id === selectedId)) {
      setSelectedId(entries[0]?.id ?? null);
    }
  }, [entries, selectedId]);

  useEffect(() => {
    if (modalOpen) {
      setError(null);
      setNotice(null);
    }
  }, [modalOpen]);

  const selected = useMemo(
    () => entries.find((entry) => entry.id === selectedId) ?? entries[0] ?? null,
    [entries, selectedId],
  );

  if (!modalOpen || !projectId || entries.length === 0) return null;

  const act = async (resolution: RecoveryResolution) => {
    if (!selected || busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const resolvedPath = await resolveEntry(selected.id, resolution);
      const workspace = useWorkspaceStore.getState();
      if (workspace.activeProject?.id === projectId) {
        await workspace.refreshTree();
      }
      const doc = useDocumentStore.getState();
      if (
        doc.projectId === projectId &&
        doc.path === selected.docPath &&
        (resolution === 'restore_recovered' || resolution === 'keep_disk')
      ) {
        await doc.reloadFromDisk();
      }
      if (resolution === 'save_as_copy') {
        setNotice(t('recovery.copySaved', { path: resolvedPath }));
      } else if (resolution === 'restore_recovered') {
        setNotice(t('recovery.restored', { path: resolvedPath }));
      } else {
        setNotice(t('recovery.keptDisk', { path: resolvedPath }));
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={modalOpen}
      onClose={closeModal}
      title={t('recovery.title')}
      size="lg"
      dismissible={!busy}
      footer={
        <>
          <Button
            variant="ghost"
            onClick={closeModal}
            disabled={busy}
          >
            {t('recovery.decideLater')}
          </Button>
          <Button
            variant="secondary"
            leftIcon={<Copy size={14} strokeWidth={1.6} />}
            disabled={busy || !selected}
            title={t('recovery.copyHint')}
            onClick={() => void act('save_as_copy')}
          >
            {t('recovery.saveAsCopy')}
          </Button>
          <Button
            variant="secondary"
            leftIcon={<FileCheck2 size={14} strokeWidth={1.6} />}
            disabled={busy || !selected}
            title={t('recovery.keepHint')}
            onClick={() => void act('keep_disk')}
          >
            {t('recovery.keepDisk')}
          </Button>
          <Button
            variant="primary"
            leftIcon={<ArchiveRestore size={14} strokeWidth={1.6} />}
            disabled={busy || !selected}
            title={t('recovery.restoreHint')}
            onClick={() => void act('restore_recovered')}
          >
            {t('recovery.restoreRecovered')}
          </Button>
        </>
      }
    >
      <div className="pyr-recovery">
        <p className="pyr-recovery__intro">{t('recovery.intro')}</p>

        {entries.length > 1 ? (
          <div className="pyr-recovery__entries" role="tablist" aria-label={t('recovery.entriesAria')}>
            {entries.map((entry) => (
              <button
                key={entry.id}
                type="button"
                role="tab"
                aria-selected={entry.id === selected?.id}
                className={`pyr-recovery__entry${entry.id === selected?.id ? ' pyr-recovery__entry--active' : ''}`}
                onClick={() => {
                  setSelectedId(entry.id);
                  setNotice(null);
                  setError(null);
                }}
              >
                <span className="pyr-recovery__entry-path">{entry.docPath || t('recovery.corrupted')}</span>
                <Badge tone={entry.reason === 'interrupted_write' ? 'warning' : 'copper'}>
                  {entry.reason === 'interrupted_write' ? t('recovery.interruptedWrite') : t('recovery.unsavedSession')}
                </Badge>
              </button>
            ))}
          </div>
        ) : null}

        {selected ? (
          <div className="pyr-recovery__detail">
            <div className="pyr-recovery__meta">
              <span className="pyr-recovery__path">{selected.docPath || t('recovery.unknownDoc')}</span>
              <Badge tone={selected.reason === 'interrupted_write' ? 'warning' : 'copper'}>
                {selected.reason === 'interrupted_write' ? t('recovery.interruptedWrite') : t('recovery.unsavedSession')}
              </Badge>
              {selected.corrupted ? (
                <Badge tone="danger">
                  <AlertTriangle size={11} strokeWidth={1.6} /> {t('recovery.corrupted')}
                </Badge>
              ) : null}
              <span className="pyr-recovery__time" title={selected.updatedAt}>
                {t('recovery.updated', { time: formatTimestamp(selected.updatedAt) })}
              </span>
            </div>

            {selected.reason === 'interrupted_write' ? (
              <p className="pyr-recovery__hint">{t('recovery.interruptedHint')}</p>
            ) : (
              <p className="pyr-recovery__hint">{t('recovery.unsavedHint')}</p>
            )}

            <DiffViewer
              oldText={selected.diskContent ?? ''}
              newText={selected.recoveredContent}
              oldLabel={t('recovery.diskVersion')}
              newLabel={t('recovery.recoveredVersion')}
            />

            <ul className="pyr-recovery__notes">
              <li>Restore Recovered Version archives the current disk file in Version History first.</li>
              <li>Keep Disk Version archives the recovered copy in Version History.</li>
              <li>Save Recovered as Copy writes a separate `.recovered-&lt;timestamp&gt;` file.</li>
            </ul>
          </div>
        ) : null}

        {error ? <p className="pyr-field__error">{error}</p> : null}
        {notice ? <p className="pyr-recovery__notice">{notice}</p> : null}
      </div>
    </Modal>
  );
}

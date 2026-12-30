import { useEffect, useMemo, useState } from 'react';
import { AlertTriangle } from 'lucide-react';
import { Badge, Button, Modal } from '@papyrion/ui';
import type { SyncConflictKind, SyncConflictStrategy } from '@papyrion/shared';
import { errorMessage, getTransport } from '../../lib/transport';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useSyncStore } from '../../stores/useSyncStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { DiffViewer } from '../recovery/DiffViewer';
import { useI18n } from '../../i18n/useI18n';


function formatTimestamp(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString();
}

export function ConflictResolutionModal() {
  const { t } = useI18n();
  const activeProjectId = useWorkspaceStore((s) => s.activeProject?.id ?? null);
  const statusByProject = useSyncStore((s) => s.statusByProject);
  const modalOpen = useSyncStore((s) => s.conflictModalOpen);
  const selectedConflictId = useSyncStore((s) => s.selectedConflictId);
  const closeConflictModal = useSyncStore((s) => s.closeConflictModal);
  const selectConflict = useSyncStore((s) => s.selectConflict);
  const resolveConflict = useSyncStore((s) => s.resolveConflict);
  const syncing = useSyncStore((s) => s.syncing);

  const fallbackProjectId = useMemo(
    () => Object.keys(statusByProject)[0] ?? null,
    [statusByProject],
  );
  const projectId = activeProjectId ?? fallbackProjectId;
  const payload = projectId ? statusByProject[projectId] : undefined;
  const conflicts = payload?.conflicts ?? [];
  const selected = useMemo(
    () => conflicts.find((conflict) => conflict.id === selectedConflictId) ?? conflicts[0] ?? null,
    [conflicts, selectedConflictId],
  );

  const docProjectId = useDocumentStore((s) => s.projectId);
  const docPath = useDocumentStore((s) => s.path);
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const activeRaw =
    activeDocument &&
    docProjectId === projectId &&
    (docPath === selected?.path || activeDocument.path === selected?.path)
      ? activeDocument.rawContent
      : undefined;

  const [loadedLocal, setLoadedLocal] = useState<string | null>(null);
  const [loadingLocal, setLoadingLocal] = useState(false);
  const [manualMode, setManualMode] = useState(false);
  const [mergedText, setMergedText] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const selectedId = selected?.id;
  const selectedPath = selected?.path;
  const selectedLocalSha = selected?.localSha256;

  useEffect(() => {
    if (!modalOpen || !selectedId) {
      setManualMode(false);
      setMergedText('');
      setError(null);
    }
  }, [modalOpen, selectedId]);

  useEffect(() => {
    if (!projectId || !selectedId || !selectedPath) {
      setLoadedLocal(null);
      return;
    }
    if (activeRaw !== undefined) {
      setLoadedLocal(activeRaw);
      setLoadingLocal(false);
      return;
    }
    if (selectedLocalSha === undefined) {
      setLoadedLocal('');
      setLoadingLocal(false);
      return;
    }
    let cancelled = false;
    setLoadingLocal(true);
    void getTransport()
      .readDocument(projectId, selectedPath)
      .then((doc) => {
        if (!cancelled) setLoadedLocal(doc.rawContent);
      })
      .catch(() => {
        if (!cancelled) setLoadedLocal('');
      })
      .finally(() => {
        if (!cancelled) setLoadingLocal(false);
      });
    return () => {
      cancelled = true;
    };
  }, [projectId, selectedId, selectedPath, selectedLocalSha, activeRaw]);

  if (!modalOpen || !projectId || !selected) return null;

  const localText = activeRaw ?? loadedLocal ?? '';
  const remoteText = selected.remoteContent ?? '';
  const localDeleted = selected.kind === 'local_deleted_remote_modified';
  const remoteDeleted = selected.kind === 'local_modified_remote_deleted';
  const kindLabel = (kind: SyncConflictKind): string =>
    kind === 'both_created'
      ? t('conflict.kindBothCreated')
      : kind === 'both_modified'
        ? t('conflict.kindBothModified')
        : kind === 'local_modified_remote_deleted'
          ? t('conflict.kindLocalModifiedRemoteDeleted')
          : t('conflict.kindLocalDeletedRemoteModified');
  const localLabel = localDeleted
    ? t('conflict.localVersionDeleted')
    : t('conflict.localVersion');
  const remoteLabel = remoteDeleted
    ? t('conflict.remoteVersionDeleted')
    : t('conflict.remoteVersion');

  const runResolve = async (strategy: SyncConflictStrategy, merged?: string) => {
    if (busy || syncing || !selected) return;
    setBusy(true);
    setError(null);
    try {
      await resolveConflict(projectId, selected.id, strategy, merged);
      setManualMode(false);
      setMergedText('');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const enterManualMode = () => {
    if (busy || syncing) return;
    setError(null);
    setManualMode(true);
    const seeded = localDeleted
      ? remoteText
      : localText.length > 0
        ? localText
        : remoteText;
    setMergedText(seeded);
  };

  const disabled = busy || syncing;

  return (
    <Modal
      open={modalOpen}
      onClose={closeConflictModal}
      title={t('conflict.title')}
      size="lg"
      dismissible={!disabled}
      footer={
        <>
          <Button variant="ghost" onClick={closeConflictModal} disabled={disabled}>
            {t('conflict.decideLater')}
          </Button>
        </>
      }
    >
      <div className="pyr-conflict">
        <p className="pyr-recovery__intro">{t('conflict.intro')}</p>

        {conflicts.length > 1 ? (
          <div className="pyr-recovery__entries" role="tablist" aria-label={t('conflict.conflictsAria')}>
            {conflicts.map((conflict) => (
              <button
                key={conflict.id}
                type="button"
                role="tab"
                aria-selected={conflict.id === selected.id}
                className={`pyr-recovery__entry${conflict.id === selected.id ? ' pyr-recovery__entry--active' : ''}`}
                onClick={() => {
                  selectConflict(conflict.id);
                  setError(null);
                }}
              >
                <span className="pyr-recovery__entry-path">{conflict.path}</span>
                <Badge tone="copper">{kindLabel(conflict.kind)}</Badge>
              </button>
            ))}
          </div>
        ) : null}

        <div className="pyr-recovery__detail">
          <div className="pyr-recovery__meta">
            <span className="pyr-recovery__path">{selected.path}</span>
            <Badge tone="copper">{kindLabel(selected.kind)}</Badge>
            <span className="pyr-recovery__time" title={selected.detectedAt}>
              {t('conflict.detected', { time: formatTimestamp(selected.detectedAt) })}
            </span>
          </div>

          {loadingLocal ? (
            <p className="pyr-recovery__hint">{t('conflict.loadingLocal')}</p>
          ) : (
            <DiffViewer
              oldText={localText}
              newText={remoteText}
              oldLabel={localLabel}
              newLabel={remoteLabel}
            />
          )}

          <div className="pyr-conflict__strategies">
            <Button
              variant="secondary"
              data-testid="conflict-keep-local"
              title={t('conflict.keepLocalTitle')}
              disabled={disabled}
              onClick={() => void runResolve('keep_local')}
            >
              {t('conflict.keepLocal')}
            </Button>
            <Button
              variant="secondary"
              data-testid="conflict-keep-remote"
              title={t('conflict.keepRemoteTitle')}
              disabled={disabled}
              onClick={() => void runResolve('keep_remote')}
            >
              {t('conflict.keepRemote')}
            </Button>
            <Button
              variant="secondary"
              data-testid="conflict-keep-both"
              title={t('conflict.keepBothTitle')}
              disabled={disabled}
              onClick={() => void runResolve('keep_both')}
            >
              {t('conflict.keepBoth')}
            </Button>
            <Button
              variant="primary"
              data-testid="conflict-manual-merge"
              title={t('conflict.manualTitle')}
              disabled={disabled}
              onClick={enterManualMode}
            >
              {t('conflict.manualMerge')}
            </Button>
          </div>

          {manualMode ? (
            <div className="pyr-conflict__manual">
              <label className="pyr-field__label" htmlFor="conflict-manual-merged">
                {t('conflict.mergedContent')}
              </label>
              <textarea
                id="conflict-manual-merged"
                className="pyr-textarea"
                aria-label={t('conflict.mergedContent')}
                data-testid="conflict-manual-textarea"
                rows={12}
                value={mergedText}
                disabled={disabled}
                onChange={(event) => setMergedText(event.target.value)}
              />
              <div className="pyr-conflict__manual-actions">
                <Button
                  variant="ghost"
                  disabled={disabled}
                  onClick={() => {
                    setManualMode(false);
                    setMergedText('');
                  }}
                >
                  {t('common.cancel')}
                </Button>
                <Button
                  variant="primary"
                  data-testid="conflict-manual-confirm"
                  disabled={disabled}
                  onClick={() => void runResolve('manual', mergedText)}
                >
                  {t('conflict.applyMerge')}
                </Button>
              </div>
            </div>
          ) : null}

          <ul className="pyr-recovery__notes">
            <li>Keep Local keeps your local file and pushes it to override the remote revision.</li>
            <li>
              Keep Remote snapshots your local version as a Pre-Restore backup in Version History
              before replacing it.
            </li>
            <li>
              Keep Both keeps your local file and saves the remote copy alongside it as a
              <code> .conflict-&lt;timestamp&gt;</code> file.
            </li>
            <li>
              Manual Merge snapshots local as a Pre-Restore backup, then saves and pushes your
              merged text.
            </li>
          </ul>
        </div>

        {error ? (
          <p className="pyr-field__error" role="alert">
            <AlertTriangle size={12} strokeWidth={1.6} /> {error}
          </p>
        ) : null}
      </div>
    </Modal>
  );
}

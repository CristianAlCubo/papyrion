import { useCallback, useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { BookmarkPlus, History as HistoryIcon } from 'lucide-react';
import { Button, Input, Modal } from '@papyrion/ui';
import type { VersionSnapshot } from '@papyrion/shared';
import { errorMessage, getTransport } from '../../lib/transport';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useUiStore } from '../../stores/useUiStore';
import { VersionPreviewModal, SnapshotKindBadge, formatSnapshotTime } from './VersionPreviewModal';
import { useI18n } from '../../i18n/useI18n';

export function VersionHistoryDrawer() {
  const { t } = useI18n();
  const projectId = useDocumentStore((s) => s.projectId);
  const docPath = useDocumentStore((s) => s.path);
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const savedSha256 = useDocumentStore((s) => s.savedSha256);
  const checkpointToken = useUiStore((s) => s.checkpointPromptToken);

  const [versions, setVersions] = useState<VersionSnapshot[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [checkpointOpen, setCheckpointOpen] = useState(false);
  const [checkpointLabel, setCheckpointLabel] = useState('');
  const [savingCheckpoint, setSavingCheckpoint] = useState(false);
  const [preview, setPreview] = useState<{ snapshot: VersionSnapshot; content: string } | null>(
    null,
  );
  const [previewLoadingId, setPreviewLoadingId] = useState<string | null>(null);

  const refreshVersions = useCallback(async () => {
    if (!projectId || !docPath) {
      setVersions([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await getTransport().listVersions(projectId, docPath);
      const sorted = [...list].sort(
        (a, b) => new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime(),
      );
      setVersions(sorted);
    } catch (err) {
      setError(errorMessage(err));
      setVersions([]);
    } finally {
      setLoading(false);
    }
  }, [projectId, docPath]);

  useEffect(() => {
    void refreshVersions();
  }, [refreshVersions, savedSha256]);

  useEffect(() => {
    if (checkpointToken > 0) {
      setCheckpointOpen(true);
      setCheckpointLabel('');
    }
  }, [checkpointToken]);

  const openCheckpointDialog = () => {
    setCheckpointLabel('');
    setCheckpointOpen(true);
  };

  const submitCheckpoint = async (event?: FormEvent) => {
    event?.preventDefault();
    if (!projectId || !docPath || savingCheckpoint) return;
    setSavingCheckpoint(true);
    setError(null);
    try {
      const flushed = await useDocumentStore.getState().flushActiveDocument();
      if (!flushed) {
        setError(t('versions.restoreError'));
        return;
      }
      const label = checkpointLabel.trim();
      await getTransport().createCheckpoint(projectId, docPath, label.length > 0 ? label : undefined);
      setCheckpointOpen(false);
      setCheckpointLabel('');
      await refreshVersions();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSavingCheckpoint(false);
    }
  };

  const openPreview = async (snapshot: VersionSnapshot) => {
    if (!projectId || !docPath) return;
    setPreviewLoadingId(snapshot.id);
    setError(null);
    try {
      const payload = await getTransport().readVersionContent(projectId, docPath, snapshot.id);
      setPreview({ snapshot: payload.snapshot ?? snapshot, content: payload.content });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setPreviewLoadingId(null);
    }
  };

  if (!activeDocument || !projectId || !docPath) {
    return (
      <div className="pyr-version-empty">
        <HistoryIcon size={20} strokeWidth={1.6} />
        <p>{t('versions.openNote')}</p>
      </div>
    );
  }

  return (
    <div className="pyr-versions">
      <div className="pyr-versions__toolbar">
        <span className="pyr-versions__count">
          {versions.length === 1
            ? t('versions.snapshotCount', { count: versions.length })
            : t('versions.snapshotCountPlural', { count: versions.length })}
        </span>
        <Button
          variant="secondary"
          size="sm"
          leftIcon={<BookmarkPlus size={14} strokeWidth={1.6} />}
          onClick={openCheckpointDialog}
        >
          {t('versions.saveCheckpoint')}
        </Button>
      </div>

      {error ? <p className="pyr-field__error">{error}</p> : null}

      {loading && versions.length === 0 ? (
        <p className="pyr-versions__hint">{t('versions.loading')}</p>
      ) : versions.length === 0 ? (
        <p className="pyr-versions__hint">{t('versions.empty')}</p>
      ) : (
        <ul className="pyr-versions__list" aria-label="Version snapshots">
          {versions.map((snapshot) => (
            <li key={snapshot.id}>
              <button
                type="button"
                className="pyr-versions__item"
                onClick={() => void openPreview(snapshot)}
                disabled={previewLoadingId === snapshot.id}
              >
                <span className="pyr-versions__item-top">
                  <SnapshotKindBadge kind={snapshot.kind} label={snapshot.label} />
                  <span className="pyr-versions__item-time" title={snapshot.createdAt}>
                    {formatSnapshotTime(snapshot.createdAt)}
                  </span>
                </span>
                <span className="pyr-versions__item-meta">
                  {t('versions.bytes', { count: snapshot.byteSize.toLocaleString() })}
                  {snapshot.kind === 'auto_interval' ? t('versions.autoSuffix') : ''}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}

      <Modal
        open={checkpointOpen}
        onClose={() => setCheckpointOpen(false)}
        title={t('versions.saveCheckpoint')}
        size="sm"
        dismissible={!savingCheckpoint}
        footer={
          <>
            <Button variant="ghost" onClick={() => setCheckpointOpen(false)} disabled={savingCheckpoint}>
              {t('common.cancel')}
            </Button>
            <Button variant="primary" onClick={() => void submitCheckpoint()} disabled={savingCheckpoint}>
              {savingCheckpoint ? t('common.busy') : t('versions.createCheckpoint')}
            </Button>
          </>
        }
      >
        <form onSubmit={(event) => void submitCheckpoint(event)}>
          <p className="pyr-modal-text">{t('versions.checkpointHint', { path: docPath ?? '' })}</p>
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="checkpoint-label">
              {t('versions.checkpointLabel')}
            </label>
            <Input
              id="checkpoint-label"
              aria-label={t('versions.checkpointLabel')}
              autoFocus
              placeholder={t('versions.checkpointPlaceholder')}
              value={checkpointLabel}
              disabled={savingCheckpoint}
              onChange={(event) => setCheckpointLabel(event.target.value)}
            />
          </div>
        </form>
      </Modal>

      {preview ? (
        <VersionPreviewModal
          projectId={projectId}
          docPath={docPath}
          snapshot={preview.snapshot}
          content={preview.content}
          onClose={() => setPreview(null)}
          onRestored={() => {
            void refreshVersions();
          }}
        />
      ) : null}
    </div>
  );
}

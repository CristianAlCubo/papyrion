import { useState } from 'react';
import { RotateCcw } from 'lucide-react';
import { Badge, Button, Modal } from '@papyrion/ui';
import type { SnapshotKind, VersionSnapshot } from '@papyrion/shared';
import { errorMessage, getTransport } from '../../lib/transport';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { DiffViewer } from '../recovery/DiffViewer';
import { useI18n } from '../../i18n/useI18n';

export interface SnapshotKindMeta {
  label: string;
  tone: 'copper' | 'neutral' | 'slate' | 'sage';
}

export function snapshotKindMeta(kind: SnapshotKind): SnapshotKindMeta {
  switch (kind) {
    case 'checkpoint':
      return { label: 'Checkpoint', tone: 'copper' };
    case 'auto_interval':
      return { label: 'Auto Snapshot', tone: 'neutral' };
    case 'pre_restore':
      return { label: 'Pre-Restore Backup', tone: 'slate' };
    case 'recovery':
      return { label: 'Recovery Archive', tone: 'sage' };
  }
}

export function formatSnapshotTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString();
}

export function SnapshotKindBadge({ kind, label }: { kind: SnapshotKind; label?: string }) {
  const { t } = useI18n();
  const meta = snapshotKindMeta(kind);
  const labelKey =
    kind === 'checkpoint'
      ? 'versions.badgeCheckpoint'
      : kind === 'auto_interval'
        ? 'versions.badgeAuto'
        : kind === 'pre_restore'
          ? 'versions.badgePreRestore'
          : 'versions.badgeRecovery';
  return (
    <span className="pyr-snapshot-badge-wrap">
      <Badge tone={meta.tone} className={`pyr-snapshot-badge pyr-snapshot-badge--${kind}`}>
        {t(labelKey)}
      </Badge>
      {kind === 'checkpoint' && label ? (
        <span className="pyr-snapshot-badge__label">{label}</span>
      ) : null}
    </span>
  );
}

export interface VersionPreviewModalProps {
  projectId: string;
  docPath: string;
  snapshot: VersionSnapshot;
  content: string;
  onClose: () => void;
  onRestored: () => void;
}

export function VersionPreviewModal({
  projectId,
  docPath,
  snapshot,
  content,
  onClose,
  onRestored,
}: VersionPreviewModalProps) {
  const { t } = useI18n();
  const currentContent = useDocumentStore((s) => s.rawContent);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const restore = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const flushed = await useDocumentStore.getState().flushActiveDocument();
      if (!flushed) {
        throw new Error(t('versions.restoreError'));
      }
      const payload = await getTransport().restoreVersion(projectId, docPath, snapshot.id);
      useDocumentStore.getState().loadDocumentPayload(payload, projectId);
      onRestored();
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open
      onClose={onClose}
      size="lg"
      title={t('versions.previewTitle')}
      dismissible={!busy}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t('versions.close')}
          </Button>
          <Button
            variant="primary"
            leftIcon={<RotateCcw size={14} strokeWidth={1.6} />}
            disabled={busy}
            onClick={() => void restore()}
          >
            {busy ? t('versions.restoring') : t('versions.restoreButton')}
          </Button>
        </>
      }
    >
      <div className="pyr-version-preview">
        <div className="pyr-version-preview__meta">
          <SnapshotKindBadge kind={snapshot.kind} label={snapshot.label} />
          <span className="pyr-version-preview__time" title={snapshot.createdAt}>
            {formatSnapshotTime(snapshot.createdAt)}
          </span>
          <span className="pyr-version-preview__size">{t('versions.bytes', { count: snapshot.byteSize.toLocaleString() })}</span>
        </div>
        <p className="pyr-version-preview__warning">{t('versions.restoreNotice')}</p>
        <DiffViewer
          oldText={currentContent}
          newText={content}
          oldLabel={t('versions.currentDoc')}
          newLabel={t('versions.snapshot')}
        />
        <details className="pyr-version-preview__content">
          <summary>{t('versions.viewContent')}</summary>
          <pre>{content}</pre>
        </details>
        {error ? <p className="pyr-field__error">{error}</p> : null}
      </div>
    </Modal>
  );
}

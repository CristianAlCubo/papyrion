import { AlertTriangle, RefreshCw } from 'lucide-react';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useSyncStore } from '../../stores/useSyncStore';
import { useI18n } from '../../i18n/useI18n';

export function SyncStatusBar() {
  const { t } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const payload = useSyncStore((s) =>
    activeProject ? s.statusByProject[activeProject.id] : undefined,
  );
  const syncing = useSyncStore((s) => s.syncing);
  const syncNow = useSyncStore((s) => s.syncNow);
  const openConflictModal = useSyncStore((s) => s.openConflictModal);

  if (!activeProject) {
    return (
      <span
        className="pyr-sync-status pyr-sync-status--local"
        data-testid="sync-status"
        data-status="none"
      >
        {t('sync.noProject')}
      </span>
    );
  }

  if (activeProject.mode === 'local') {
    return (
      <span
        className="pyr-sync-status pyr-sync-status--local"
        data-testid="sync-status"
        data-status="local_only"
      >
        {t('sync.localOnly')}
      </span>
    );
  }

  const conflictCount = payload?.conflictCount ?? payload?.conflicts.length ?? 0;
  const status: string = syncing ? 'syncing' : payload?.status ?? 'offline';

  let label = t('sync.offline');
  let toneClass = 'pyr-sync-status--offline';
  let dataStatus = status;

  if (syncing || status === 'syncing') {
    label = t('sync.syncing');
    toneClass = 'pyr-sync-status--syncing';
    dataStatus = 'syncing';
  } else if (status === 'conflicts' || conflictCount > 0) {
    const count = conflictCount > 0 ? conflictCount : 1;
    label = count === 1 ? t('sync.conflictOne', { count }) : t('sync.conflictMany', { count });
    toneClass = 'pyr-sync-status--conflicts';
    dataStatus = 'conflicts';
  } else if (status === 'synced') {
    label = t('sync.synced');
    toneClass = 'pyr-sync-status--synced';
    dataStatus = 'synced';
  } else if (status === 'offline') {
    label = t('sync.offline');
    toneClass = 'pyr-sync-status--offline';
    dataStatus = 'offline';
  } else if (status === 'local_only') {
    label = t('sync.localOnly');
    toneClass = 'pyr-sync-status--local';
    dataStatus = 'local_only';
  }

  const showConflictButton = dataStatus === 'conflicts';

  return (
    <span className="pyr-sync-status" data-testid="sync-status" data-status={dataStatus}>
      {showConflictButton ? (
        <button
          type="button"
          className={`pyr-sync-status__label pyr-sync-status__conflicts ${toneClass}`}
          data-testid="sync-conflicts-button"
          title={payload?.message ?? t('sync.reviewConflicts')}
          onClick={() => openConflictModal()}
        >
          <AlertTriangle size={12} strokeWidth={1.6} />
          {label}
        </button>
      ) : (
        <span
          className={`pyr-sync-status__label ${toneClass}`}
          title={payload?.message}
          data-testid="sync-status-label"
        >
          {label}
        </span>
      )}
      <button
        type="button"
        className="pyr-sync-status__sync-now"
        aria-label={t('sync.syncNow')}
        title={t('sync.syncNow')}
        disabled={syncing}
        onClick={() => {
          void syncNow(activeProject.id);
        }}
      >
        <RefreshCw
          size={11}
          strokeWidth={1.6}
          className={syncing ? 'pyr-spin' : undefined}
        />
        {t('sync.syncNow')}
      </button>
    </span>
  );
}

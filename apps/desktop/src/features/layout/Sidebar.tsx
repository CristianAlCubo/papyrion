import { FilePlus2, FolderPlus, PenTool } from 'lucide-react';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { ProjectSelector } from '../projects/ProjectSelector';
import { FileTree } from '../explorer/FileTree';
import { MetadataFilterBar } from '../explorer/MetadataFilterBar';
import { formatShortcut } from '../../lib/shortcuts';
import { useI18n } from '../../i18n/useI18n';

export function Sidebar() {
  const { t } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const sidebarWidthPx = usePreferencesStore((s) => s.settings.sidebarWidthPx);
  const startDraft = useWorkspaceStore((s) => s.startDraft);

  return (
    <aside className="papyrion-sidebar" style={{ width: `${sidebarWidthPx}px` }} aria-label={t('sidebar.explorer')}>
      <div className="papyrion-sidebar__header">
        <ProjectSelector />
      </div>

      {activeProject ? <MetadataFilterBar /> : null}

      {activeProject ? (
        <div className="papyrion-explorer-bar">
          <span className="papyrion-explorer-bar__title">{t('sidebar.explorer')}</span>
          <div className="papyrion-explorer-bar__actions">
            <button
              type="button"
              className="pyr-tree-row__action"
              aria-label={t('sidebar.newNote')}
              title={`${t('sidebar.newNote')} (${formatShortcut('newNote')})`}
              onClick={() => startDraft('note')}
            >
              <FilePlus2 size={15} strokeWidth={1.6} />
            </button>
            <button
              type="button"
              className="pyr-tree-row__action"
              aria-label={t('sidebar.newFolder')}
              title={t('sidebar.newFolder')}
              onClick={() => startDraft('folder')}
            >
              <FolderPlus size={15} strokeWidth={1.6} />
            </button>
            <button
              type="button"
              className="pyr-tree-row__action"
              aria-label={t('sidebar.newBoard')}
              title={t('sidebar.newBoard')}
              onClick={() => startDraft('board')}
            >
              <PenTool size={15} strokeWidth={1.6} />
            </button>
          </div>
        </div>
      ) : null}

      <div className="papyrion-sidebar__tree">
        {activeProject ? (
          <FileTree />
        ) : (
          <p className="pyr-tree-empty">{t('sidebar.emptyHint')}</p>
        )}
      </div>
    </aside>
  );
}

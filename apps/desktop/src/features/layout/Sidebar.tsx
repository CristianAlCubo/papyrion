import { useState } from 'react';
import { FilePlus2, FolderPlus, PenTool } from 'lucide-react';
import { Button } from '@papyrion/ui';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { ProjectSelector } from '../projects/ProjectSelector';
import { FileTree } from '../explorer/FileTree';
import { MetadataFilterBar } from '../explorer/MetadataFilterBar';
import { CreateEntryModal } from '../explorer/EntryActionModals';
import type { CreateEntryKind } from '../explorer/EntryActionModals';
import { useI18n } from '../../i18n/useI18n';

export function Sidebar() {
  const { t } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const sidebarWidthPx = usePreferencesStore((s) => s.settings.sidebarWidthPx);
  const [createKind, setCreateKind] = useState<CreateEntryKind | null>(null);

  return (
    <aside className="papyrion-sidebar" style={{ width: `${sidebarWidthPx}px` }} aria-label={t('sidebar.explorer')}>
      <div className="papyrion-sidebar__header">
        <ProjectSelector />
        <div className="papyrion-sidebar__actions">
          <Button
            variant="ghost"
            size="sm"
            leftIcon={<FilePlus2 size={15} strokeWidth={1.6} />}
            title={t('sidebar.newNote')}
            aria-label={t('sidebar.newNote')}
            disabled={!activeProject}
            onClick={() => setCreateKind('note')}
          >
            {t('sidebar.note')}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            leftIcon={<PenTool size={15} strokeWidth={1.6} />}
            title={t('sidebar.newBoard')}
            aria-label={t('sidebar.newBoard')}
            disabled={!activeProject}
            onClick={() => setCreateKind('board')}
          >
            {t('sidebar.board')}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            leftIcon={<FolderPlus size={15} strokeWidth={1.6} />}
            title={t('sidebar.newFolder')}
            aria-label={t('sidebar.newFolder')}
            disabled={!activeProject}
            onClick={() => setCreateKind('folder')}
          >
            {t('sidebar.folder')}
          </Button>
        </div>
      </div>

      {activeProject ? <MetadataFilterBar /> : null}

      <div className="papyrion-sidebar__tree">
        {activeProject ? (
          <FileTree />
        ) : (
          <p className="pyr-tree-empty">{t('sidebar.emptyHint')}</p>
        )}
      </div>

      <CreateEntryModal kind={createKind} onClose={() => setCreateKind(null)} />
    </aside>
  );
}

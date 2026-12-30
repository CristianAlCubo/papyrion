import { useEffect, useRef, useState } from 'react';
import type { FormEvent } from 'react';
import { Check, ChevronDown, CloudDownload, FolderOpen, Plus, Trash2 } from 'lucide-react';
import { Button, Input, Modal } from '@papyrion/ui';
import type { ProjectSummary } from '@papyrion/shared';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { isTauriRuntime } from '../../lib/transport';
import { pickDirectory } from '../../lib/dialogs';
import { CreateProjectModal } from './CreateProjectModal';
import { ConnectRemoteModal } from './ConnectRemoteModal';
import { useI18n } from '../../i18n/useI18n';

export function ProjectSelector() {
  const { t } = useI18n();
  const projects = useWorkspaceStore((s) => s.projects);
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const activateProject = useWorkspaceStore((s) => s.activateProject);
  const openLocalProject = useWorkspaceStore((s) => s.openLocalProject);
  const removeProject = useWorkspaceStore((s) => s.removeProject);

  const [menuOpen, setMenuOpen] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [connectOpen, setConnectOpen] = useState(false);
  const [removeTarget, setRemoveTarget] = useState<ProjectSummary | null>(null);
  const [openFolderPath, setOpenFolderPath] = useState<string | null>(null);
  const [openFolderError, setOpenFolderError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const handlePointer = (event: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener('mousedown', handlePointer);
    return () => document.removeEventListener('mousedown', handlePointer);
  }, [menuOpen]);

  const chooseProject = async (project: ProjectSummary) => {
    setMenuOpen(false);
    await activateProject(project);
  };

  const handleOpenExisting = async () => {
    setMenuOpen(false);
    const selected = await pickDirectory(t('project.pickExisting'));
    if (selected) {
      setOpenFolderError(null);
      await openLocalProject(selected);
    } else if (!isTauriRuntime()) {
      setOpenFolderPath('');
      setOpenFolderError(null);
    }
  };

  const submitOpenFolder = async (event?: FormEvent) => {
    event?.preventDefault();
    const path = (openFolderPath ?? '').trim();
    if (!path) {
      setOpenFolderError(t('project.openFolderMissing'));
      return;
    }
    setBusy(true);
    setOpenFolderError(null);
    const summary = await openLocalProject(path);
    setBusy(false);
    if (summary) {
      setOpenFolderPath(null);
    } else {
      setOpenFolderError(useWorkspaceStore.getState().error ?? t('project.couldNotOpen'));
    }
  };

  const confirmRemove = async () => {
    if (!removeTarget) return;
    setBusy(true);
    await removeProject(removeTarget.id);
    setBusy(false);
    setRemoveTarget(null);
  };

  return (
    <div className="pyr-project-selector" ref={containerRef}>
      <button
        type="button"
        className="pyr-project-selector__trigger"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        aria-label={t('project.switch')}
        onClick={() => setMenuOpen((open) => !open)}
      >
        <FolderOpen size={15} strokeWidth={1.6} />
        <span className="pyr-project-selector__label">
          {activeProject ? activeProject.name : t('project.select')}
        </span>
        <ChevronDown size={14} strokeWidth={1.6} />
      </button>

      {menuOpen ? (
        <div className="pyr-project-menu" role="menu">
          <div className="pyr-project-menu__section">{t('project.projects')}</div>
          {projects.length === 0 ? (
            <div className="pyr-project-menu__empty">{t('project.none')}</div>
          ) : (
            projects.map((project) => (
              <div className="pyr-project-menu__item" key={project.id} role="none">
                <button
                  type="button"
                  role="menuitem"
                  className="pyr-project-menu__project"
                  onClick={() => void chooseProject(project)}
                >
                  <span className="pyr-project-menu__check">
                    {activeProject?.id === project.id ? <Check size={13} strokeWidth={1.8} /> : null}
                  </span>
                  <span className="pyr-project-menu__meta">
                    <span className="pyr-project-menu__name">{project.name}</span>
                    <span className="pyr-project-menu__path">{project.rootPath}</span>
                  </span>
                </button>
                <button
                  type="button"
                  className="pyr-project-menu__remove"
                  aria-label={t('project.removeNamed', { name: project.name })}
                  title={t('project.removeTitle')}
                  onClick={() => {
                    setMenuOpen(false);
                    setRemoveTarget(project);
                  }}
                >
                  <Trash2 size={14} strokeWidth={1.6} />
                </button>
              </div>
            ))
          )}

          <div className="pyr-project-menu__divider" />
          <button
            type="button"
            role="menuitem"
            className="pyr-project-menu__action"
            onClick={() => {
              setMenuOpen(false);
              setCreateOpen(true);
            }}
          >
            <Plus size={14} strokeWidth={1.6} />
            {t('project.newLocal')}
          </button>
          <button
            type="button"
            role="menuitem"
            className="pyr-project-menu__action"
            onClick={() => void handleOpenExisting()}
          >
            <FolderOpen size={14} strokeWidth={1.6} />
            {t('project.openExisting')}
          </button>
          <button
            type="button"
            role="menuitem"
            className="pyr-project-menu__action"
            onClick={() => {
              setMenuOpen(false);
              setConnectOpen(true);
            }}
          >
            <CloudDownload size={14} strokeWidth={1.6} />
            {t('project.connectRemote')}
          </button>
        </div>
      ) : null}

      <CreateProjectModal open={createOpen} onClose={() => setCreateOpen(false)} />
      <ConnectRemoteModal open={connectOpen} onClose={() => setConnectOpen(false)} />

      <Modal
        open={removeTarget !== null}
        onClose={() => setRemoveTarget(null)}
        title={t('project.removeModalTitle')}
        size="sm"
        dismissible={!busy}
        footer={
          <>
            <Button variant="ghost" onClick={() => setRemoveTarget(null)} disabled={busy}>
              {t('common.cancel')}
            </Button>
            <Button variant="danger" onClick={() => void confirmRemove()} disabled={busy}>
              {busy ? t('common.removing') : t('common.remove')}
            </Button>
          </>
        }
      >
        <p className="pyr-modal-text">
          {t('project.removeConfirm', { name: removeTarget?.name ?? '' })}
        </p>
        <p className="pyr-modal-warning">{t('project.removeWarning')}</p>
      </Modal>

      <Modal
        open={openFolderPath !== null}
        onClose={() => setOpenFolderPath(null)}
        title={t('project.openFolderTitle')}
        dismissible={!busy}
        footer={
          <>
            <Button variant="ghost" onClick={() => setOpenFolderPath(null)} disabled={busy}>
              {t('common.cancel')}
            </Button>
            <Button variant="primary" onClick={() => void submitOpenFolder()} disabled={busy}>
              {busy ? t('common.opening') : t('project.openFolderButton')}
            </Button>
          </>
        }
      >
        <form onSubmit={(event) => void submitOpenFolder(event)}>
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="open-project-path">
              {t('project.openFolderLabel')}
            </label>
            <Input
              id="open-project-path"
              value={openFolderPath ?? ''}
              autoFocus
              placeholder={t('project.openFolderPlaceholder')}
              invalid={Boolean(openFolderError)}
              onChange={(event) => setOpenFolderPath(event.target.value)}
            />
          </div>
          {openFolderError ? <p className="pyr-field__error">{openFolderError}</p> : null}
        </form>
      </Modal>
    </div>
  );
}

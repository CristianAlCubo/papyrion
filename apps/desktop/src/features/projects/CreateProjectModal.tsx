import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { Button, Input, Modal } from '@papyrion/ui';
import type { ProjectSummary } from '@papyrion/shared';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { isTauriRuntime } from '../../lib/transport';
import { pickDirectory } from '../../lib/dialogs';
import { useI18n } from '../../i18n/useI18n';

export interface CreateProjectModalProps {
  open: boolean;
  onClose: () => void;
  onCreated?: (project: ProjectSummary) => void;
}

export function CreateProjectModal({ open, onClose, onCreated }: CreateProjectModalProps) {
  const { t } = useI18n();
  const createLocalProject = useWorkspaceStore((s) => s.createLocalProject);
  const clearError = useWorkspaceStore((s) => s.clearError);
  const [name, setName] = useState('');
  const [rootPath, setRootPath] = useState('');
  const [localError, setLocalError] = useState<string | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (open) {
      setName('');
      setRootPath('');
      setLocalError(null);
      setHint(null);
      setBusy(false);
      clearError();
    }
  }, [open, clearError]);

  const browse = async () => {
    setHint(null);
    const selected = await pickDirectory(t('createProject.pickFolder'));
    if (selected) {
      setRootPath(selected);
      if (!name.trim()) {
        const folder = selected.split(/[\\/]/).filter(Boolean).pop();
        if (folder) setName(folder);
      }
    } else if (!isTauriRuntime()) {
      setHint(t('createProject.browserHint'));
    }
  };

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    const trimmedName = name.trim();
    const trimmedPath = rootPath.trim();
    if (!trimmedName) {
      setLocalError(t('createProject.nameRequired'));
      return;
    }
    if (!trimmedPath) {
      setLocalError(t('createProject.pathRequired'));
      return;
    }
    setBusy(true);
    setLocalError(null);
    const summary = await createLocalProject(trimmedName, trimmedPath);
    setBusy(false);
    if (summary) {
      onCreated?.(summary);
      onClose();
    } else {
      setLocalError(useWorkspaceStore.getState().error ?? t('createProject.couldNotCreate'));
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={t('createProject.title')}
      dismissible={!busy}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t('common.cancel')}
          </Button>
          <Button variant="primary" onClick={() => void submit()} disabled={busy}>
            {busy ? t('common.creating') : t('createProject.create')}
          </Button>
        </>
      }
    >
      <form onSubmit={(event) => void submit(event)}>
        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="new-project-name">
            {t('createProject.name')}
          </label>
          <Input
            id="new-project-name"
            value={name}
            autoFocus
            placeholder={t('createProject.namePlaceholder')}
            invalid={Boolean(localError) && !name.trim()}
            onChange={(event) => setName(event.target.value)}
          />
        </div>
        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="new-project-path">
            {t('createProject.folder')}
          </label>
          <div className="pyr-input-row">
            <Input
              id="new-project-path"
              value={rootPath}
              placeholder={t('createProject.folderPlaceholder')}
              invalid={Boolean(localError) && !rootPath.trim()}
              onChange={(event) => setRootPath(event.target.value)}
            />
            <Button variant="secondary" onClick={() => void browse()}>
              {t('common.browse')}
            </Button>
          </div>
          <span className="pyr-field__hint">
            {t('createProject.hint')}
          </span>
          {hint ? <span className="pyr-field__hint">{hint}</span> : null}
        </div>
        {localError ? <p className="pyr-field__error">{localError}</p> : null}
      </form>
    </Modal>
  );
}

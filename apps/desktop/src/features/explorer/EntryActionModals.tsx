import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { Button, Input, Modal } from '@papyrion/ui';
import type { FileNode } from '@papyrion/shared';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useToastStore } from '../../stores/useToastStore';
import { useI18n } from '../../i18n/useI18n';

export type CreateEntryKind = 'note' | 'board' | 'folder';

function errorFromStore(): string | null {
  return useWorkspaceStore.getState().error;
}

export interface RenameMoveModalProps {
  node: FileNode | null;
  onClose: () => void;
}

export function RenameMoveModal({ node, onClose }: RenameMoveModalProps) {
  const { t } = useI18n();
  const renameOrMove = useWorkspaceStore((s) => s.renameOrMove);
  const clearError = useWorkspaceStore((s) => s.clearError);
  const [toPath, setToPath] = useState('');
  const [updateReferences, setUpdateReferences] = useState(true);
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (node) {
      setToPath(node.path);
      setUpdateReferences(true);
      setLocalError(null);
      clearError();
    }
  }, [node, clearError]);

  if (!node) return null;

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    const trimmed = toPath.trim().replace(/^\/+|\/+$/g, '');
    if (!trimmed) {
      setLocalError(t('entry.destRequired'));
      return;
    }
    if (trimmed === node.path) {
      onClose();
      return;
    }
    setBusy(true);
    setLocalError(null);
    // Flush pending edits before the backend rewrites references on disk.
    const flushed = await useDocumentStore.getState().flushActiveDocument();
    if (!flushed) {
      setBusy(false);
      setLocalError(t('entry.flushFailed'));
      return;
    }
    const previousActivePath = useDocumentStore.getState().path;
    const result = await renameOrMove(node.path, trimmed, updateReferences);
    if (result !== null) {
      const count = result.length;
      useToastStore
        .getState()
        .showToast(t('entry.movedToast', { count }), 'success');

      const projectId = useWorkspaceStore.getState().activeProject?.id;
      const docStore = useDocumentStore.getState();
      if (projectId && previousActivePath) {
        const activeMoved =
          previousActivePath === node.path ||
          previousActivePath.startsWith(`${node.path}/`);
        if (activeMoved) {
          const nextPath =
            trimmed + previousActivePath.slice(node.path.length);
          useWorkspaceStore.getState().selectPath(nextPath);
          await useDocumentStore.getState().openDocument(projectId, nextPath);
        } else if (result.includes(previousActivePath)) {
          // Another note's references were rewritten on disk; reload cleanly.
          await docStore.reloadFromDisk();
        }
      }
      setBusy(false);
      onClose();
    } else {
      setBusy(false);
      setLocalError(errorFromStore() ?? t('entry.couldNotRename'));
    }
  };

  return (
    <Modal
      open={node !== null}
      onClose={onClose}
      title={node.kind === 'folder' ? t('entry.renameFolder') : t('entry.renameFile')}
      dismissible={!busy}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t('common.cancel')}
          </Button>
          <Button variant="primary" onClick={() => void submit()} disabled={busy}>
            {busy ? t('common.applying') : t('entry.renameButton')}
          </Button>
        </>
      }
    >
      <form onSubmit={(event) => void submit(event)}>
        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="entry-rename-path">
            {t('entry.destination')}
          </label>
          <Input
            id="entry-rename-path"
            value={toPath}
            autoFocus
            onChange={(event) => setToPath(event.target.value)}
            placeholder="Notes/Renamed.md"
            invalid={Boolean(localError)}
          />
        </div>
        <label className="pyr-checkbox-row" htmlFor="entry-update-references">
          <input
            id="entry-update-references"
            type="checkbox"
            checked={updateReferences}
            onChange={(event) => setUpdateReferences(event.target.checked)}
          />
          <span>{t('entry.updateRefs')}</span>
        </label>
        <p className="pyr-field__hint">
          {t('entry.updateRefsHint')}
        </p>
        {localError ? <p className="pyr-field__error">{localError}</p> : null}
      </form>
    </Modal>
  );
}

export interface DeleteEntryModalProps {
  node: FileNode | null;
  onClose: () => void;
}

export function DeleteEntryModal({ node, onClose }: DeleteEntryModalProps) {
  const { t } = useI18n();
  const deleteEntry = useWorkspaceStore((s) => s.deleteEntry);
  const clearError = useWorkspaceStore((s) => s.clearError);
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (node) {
      setLocalError(null);
      clearError();
    }
  }, [node, clearError]);

  if (!node) return null;

  const confirm = async () => {
    setBusy(true);
    setLocalError(null);
    const ok = await deleteEntry(node.path);
    setBusy(false);
    if (ok) {
      onClose();
    } else {
      setLocalError(errorFromStore() ?? t('entry.couldNotDelete'));
    }
  };

  return (
    <Modal
      open={node !== null}
      onClose={onClose}
      title={node.kind === 'folder' ? t('entry.deleteFolder') : t('entry.deleteFile')}
      size="sm"
      dismissible={!busy}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t('common.cancel')}
          </Button>
          <Button variant="danger" onClick={() => void confirm()} disabled={busy}>
            {busy ? t('common.deleting') : t('common.delete')}
          </Button>
        </>
      }
    >
      <p className="pyr-modal-text">
        {node.kind === 'folder'
          ? t('entry.deleteFolderConfirm')
          : t('entry.deleteFileConfirm')}
      </p>
      <p className="pyr-modal-path">{node.path}</p>
      {localError ? <p className="pyr-field__error">{localError}</p> : null}
    </Modal>
  );
}

export interface CreateEntryModalProps {
  kind: CreateEntryKind | null;
  onClose: () => void;
}

function defaultPathFor(kind: CreateEntryKind, selectedPath: string | null): string {
  const idx = selectedPath?.lastIndexOf('/') ?? -1;
  const folder = selectedPath && idx > 0 ? selectedPath.slice(0, idx) : kind === 'note' ? 'Notes' : kind === 'board' ? 'Boards' : 'Notes';
  if (kind === 'note') return `${folder}/Untitled.md`;
  if (kind === 'board') return `${folder}/Untitled.excalidraw`;
  return `${folder}/New Folder`;
}

export function CreateEntryModal({ kind, onClose }: CreateEntryModalProps) {
  const { t } = useI18n();
  const createDocument = useWorkspaceStore((s) => s.createDocument);
  const createBoard = useWorkspaceStore((s) => s.createBoard);
  const createFolder = useWorkspaceStore((s) => s.createFolder);
  const clearError = useWorkspaceStore((s) => s.clearError);
  const selectedPath = useWorkspaceStore((s) => s.selectedPath);
  const [path, setPath] = useState('');
  const [title, setTitle] = useState('');
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (kind) {
      setPath(defaultPathFor(kind, selectedPath));
      setTitle('');
      setLocalError(null);
      clearError();
    }
    // Reset only when the modal opens with a new kind; selectedPath captured at open time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind]);

  if (!kind) return null;

  const titles: Record<CreateEntryKind, string> = {
    note: t('entry.newNote'),
    board: t('entry.newBoard'),
    folder: t('entry.newFolder'),
  };

  const submit = async (event?: FormEvent) => {
    event?.preventDefault();
    const trimmed = path.trim().replace(/^\/+|\/+$/g, '');
    if (!trimmed) {
      setLocalError(t('entry.pathRequired'));
      return;
    }
    setBusy(true);
    setLocalError(null);
    let ok = false;
    if (kind === 'note') {
      ok = (await createDocument(trimmed, title.trim() || undefined)) !== null;
    } else if (kind === 'board') {
      ok = (await createBoard(trimmed)) !== null;
    } else {
      ok = (await createFolder(trimmed)) !== null;
    }
    setBusy(false);
    if (ok) {
      onClose();
    } else {
      setLocalError(errorFromStore() ?? t('entry.couldNotCreate'));
    }
  };

  return (
    <Modal
      open={kind !== null}
      onClose={onClose}
      title={titles[kind]}
      dismissible={!busy}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t('common.cancel')}
          </Button>
          <Button variant="primary" onClick={() => void submit()} disabled={busy}>
            {busy ? t('common.creating') : t('entry.createButton')}
          </Button>
        </>
      }
    >
      <form onSubmit={(event) => void submit(event)}>
        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="entry-create-path">
            {t('entry.relativePath')}
          </label>
          <Input
            id="entry-create-path"
            value={path}
            autoFocus
            onChange={(event) => setPath(event.target.value)}
            invalid={Boolean(localError)}
          />
          <span className="pyr-field__hint">
            {kind === 'note'
              ? t('entry.createNotePathHint')
              : kind === 'board'
                ? t('entry.createBoardPathHint')
                : t('entry.createFolderPathHint')}
          </span>
        </div>
        {kind === 'note' ? (
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="entry-create-title">
              {t('entry.titleOptional')}
            </label>
            <Input
              id="entry-create-title"
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder={t('entry.titleDefaults')}
            />
          </div>
        ) : null}
        {localError ? <p className="pyr-field__error">{localError}</p> : null}
      </form>
    </Modal>
  );
}

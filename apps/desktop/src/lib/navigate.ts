import type { FileNode } from '@papyrion/shared';
import { getTransport } from './transport';
import { useDocumentStore } from '../stores/useDocumentStore';
import { useWorkspaceStore } from '../stores/useWorkspaceStore';
import { useToastStore } from '../stores/useToastStore';
import { flattenFileNodes, resolveLinkTarget, titleFromRawLink } from './navigation';

export interface NavigateOptions {
  rootRelative?: boolean;
  createIfMissing?: boolean;
  sourceDocPath?: string | null;
}

/**
 * Resolves and opens a wikilink / relative link target. Flushes the active
 * document (inside `openDocument`), optionally creates missing notes, and
 * keeps the explorer selection in sync.
 */
export async function navigateToTarget(
  projectId: string,
  rawTarget: string,
  options: NavigateOptions = {},
): Promise<boolean> {
  const workspace = useWorkspaceStore.getState();
  if (workspace.activeProject?.id !== projectId) return false;
  const files: FileNode[] = workspace.tree;
  const docPath = options.sourceDocPath ?? useDocumentStore.getState().path;
  const resolved = resolveLinkTarget(files, docPath, rawTarget, {
    rootRelative: options.rootRelative,
  });
  if (!resolved.path) return false;

  if (!resolved.exists && options.createIfMissing) {
    try {
      await getTransport().createDocument(projectId, resolved.path, titleFromRawLink(rawTarget));
      await useWorkspaceStore.getState().refreshTree();
      resolved.exists = true;
    } catch {
      useToastStore.getState().showToast(`Could not create ${resolved.path}`, 'error');
      return false;
    }
  }

  if (!resolved.exists) {
    useToastStore.getState().showToast(`Note not found: ${resolved.path}`, 'warning');
    return false;
  }

  useWorkspaceStore.getState().selectPath(resolved.path);
  if (resolved.path.toLowerCase().endsWith('.excalidraw')) {
    await useDocumentStore.getState().flushActiveDocument();
    useDocumentStore.getState().reset();
    return true;
  }
  return useDocumentStore.getState().openDocument(projectId, resolved.path);
}

/** Creates a missing note for a broken reference and refreshes project links. */
export async function createMissingNoteForLink(
  projectId: string,
  rawText: string,
  sourceDocPath: string | null,
): Promise<string | null> {
  const tree = useWorkspaceStore.getState().tree;
  const resolved = resolveLinkTarget(
    flattenFileNodes(tree).length >= 0 ? tree : [],
    sourceDocPath,
    rawText,
    { rootRelative: true },
  );
  const targetPath = resolved.path;
  if (!targetPath) return null;
  try {
    await getTransport().createDocument(projectId, targetPath, titleFromRawLink(rawText));
    await useWorkspaceStore.getState().refreshTree();
    return targetPath;
  } catch {
    return null;
  }
}

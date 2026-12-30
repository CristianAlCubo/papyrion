import { useState } from 'react';
import type { FileNode } from '@papyrion/shared';
import {
  filterInternalNodes,
  sortFileNodes,
  useWorkspaceStore,
} from '../../stores/useWorkspaceStore';
import { useExplorerFilterStore } from '../../stores/useExplorerFilterStore';
import { FileTreeItem } from './FileTreeItem';
import { DeleteEntryModal, RenameMoveModal } from './EntryActionModals';
import { useI18n } from '../../i18n/useI18n';

type PendingAction = { type: 'rename' | 'delete'; node: FileNode } | null;

function filterTreeByPaths(nodes: FileNode[], allowed: Set<string>): FileNode[] {
  const result: FileNode[] = [];
  for (const node of nodes) {
    if (node.kind === 'folder') {
      const children = node.children ? filterTreeByPaths(node.children, allowed) : [];
      if (children.length > 0 || allowed.has(node.path)) {
        result.push({ ...node, children });
      }
    } else if (allowed.has(node.path)) {
      result.push(node);
    }
  }
  return result;
}

export function FileTree() {
  const { t } = useI18n();
  const tree = useWorkspaceStore((s) => s.tree);
  const selectedPath = useWorkspaceStore((s) => s.selectedPath);
  const expandedFolders = useWorkspaceStore((s) => s.expandedFolders);
  const toggleFolder = useWorkspaceStore((s) => s.toggleFolder);
  const selectPath = useWorkspaceStore((s) => s.selectPath);
  const matchedPaths = useExplorerFilterStore((s) => s.matchedPaths);
  const [action, setAction] = useState<PendingAction>(null);

  const baseNodes = sortFileNodes(filterInternalNodes(tree));
  const nodes =
    matchedPaths === null
      ? baseNodes
      : filterTreeByPaths(baseNodes, new Set(matchedPaths));

  return (
    <div className="pyr-tree-host">
      {nodes.length === 0 ? (
        <p className="pyr-tree-empty">{t('tree.empty')}</p>
      ) : (
        <ul role="tree" aria-label={t('tree.aria')} className="pyr-tree">
          {nodes.map((node) => (
            <FileTreeItem
              key={node.path}
              node={node}
              depth={0}
              selectedPath={selectedPath}
              expandedFolders={expandedFolders}
              onToggleFolder={toggleFolder}
              onSelect={selectPath}
              onRequestRename={(target) => setAction({ type: 'rename', node: target })}
              onRequestDelete={(target) => setAction({ type: 'delete', node: target })}
            />
          ))}
        </ul>
      )}

      <RenameMoveModal
        node={action?.type === 'rename' ? action.node : null}
        onClose={() => setAction(null)}
      />
      <DeleteEntryModal
        node={action?.type === 'delete' ? action.node : null}
        onClose={() => setAction(null)}
      />
    </div>
  );
}

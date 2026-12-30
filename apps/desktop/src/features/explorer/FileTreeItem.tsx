import {
  ChevronDown,
  ChevronRight,
  File,
  FileText,
  Film,
  Folder,
  Image as ImageIcon,
  Music,
  Pencil,
  PenTool,
  Trash2,
} from 'lucide-react';
import type { FileKind, FileNode } from '@papyrion/shared';
import { sortFileNodes } from '../../stores/useWorkspaceStore';
import { useI18n } from '../../i18n/useI18n';

function iconForKind(kind: FileKind, expanded: boolean) {
  switch (kind) {
    case 'folder':
      return expanded ? (
        <Folder size={15} strokeWidth={1.6} />
      ) : (
        <Folder size={15} strokeWidth={1.6} />
      );
    case 'markdown':
      return <FileText size={15} strokeWidth={1.6} />;
    case 'excalidraw':
      return <PenTool size={15} strokeWidth={1.6} />;
    case 'image':
      return <ImageIcon size={15} strokeWidth={1.6} />;
    case 'video':
      return <Film size={15} strokeWidth={1.6} />;
    case 'audio':
      return <Music size={15} strokeWidth={1.6} />;
    default:
      return <File size={15} strokeWidth={1.6} />;
  }
}

export interface FileTreeItemProps {
  node: FileNode;
  depth: number;
  selectedPath: string | null;
  expandedFolders: Record<string, boolean>;
  onToggleFolder: (path: string) => void;
  onSelect: (path: string) => void;
  onRequestRename: (node: FileNode) => void;
  onRequestDelete: (node: FileNode) => void;
}

export function FileTreeItem({
  node,
  depth,
  selectedPath,
  expandedFolders,
  onToggleFolder,
  onSelect,
  onRequestRename,
  onRequestDelete,
}: FileTreeItemProps) {
  const { t } = useI18n();
  const isFolder = node.kind === 'folder';
  const expanded = isFolder && Boolean(expandedFolders[node.path]);
  const selected = selectedPath === node.path;
  const children = node.children ? sortFileNodes(node.children) : [];

  return (
    <li
      role="treeitem"
      aria-expanded={isFolder ? expanded : undefined}
      aria-selected={selected}
      className="pyr-tree-item"
    >
      <div
        className={`pyr-tree-row${selected ? ' pyr-tree-row--selected' : ''}`}
        style={{ paddingLeft: `${8 + depth * 14}px` }}
      >
        {isFolder ? (
          <button
            type="button"
            className="pyr-tree-row__toggle"
            aria-label={expanded ? t('tree.collapse', { name: node.name }) : t('tree.expand', { name: node.name })}
            onClick={(event) => {
              event.stopPropagation();
              onToggleFolder(node.path);
            }}
          >
            {expanded ? (
              <ChevronDown size={13} strokeWidth={1.6} />
            ) : (
              <ChevronRight size={13} strokeWidth={1.6} />
            )}
          </button>
        ) : (
          <span className="pyr-tree-row__toggle pyr-tree-row__toggle--spacer" aria-hidden="true" />
        )}

        <button
          type="button"
          className="pyr-tree-row__main"
          title={node.path}
          onClick={() => {
            if (isFolder) {
              onToggleFolder(node.path);
            } else {
              onSelect(node.path);
            }
          }}
        >
          <span className={`pyr-tree-row__icon pyr-tree-row__icon--${node.kind}`}>
            {iconForKind(node.kind, expanded)}
          </span>
          <span className="pyr-tree-row__name">{node.name}</span>
        </button>

        <span className="pyr-tree-row__actions">
          <button
            type="button"
            className="pyr-tree-row__action"
            aria-label={t('tree.renameMoveNamed', { name: node.name })}
            title={t('tree.renameMove')}
            onClick={(event) => {
              event.stopPropagation();
              onRequestRename(node);
            }}
          >
            <Pencil size={13} strokeWidth={1.6} />
          </button>
          <button
            type="button"
            className="pyr-tree-row__action pyr-tree-row__action--danger"
            aria-label={t('tree.deleteNamed', { name: node.name })}
            title={t('tree.delete')}
            onClick={(event) => {
              event.stopPropagation();
              onRequestDelete(node);
            }}
          >
            <Trash2 size={13} strokeWidth={1.6} />
          </button>
        </span>
      </div>

      {isFolder && expanded && children.length > 0 ? (
        <ul role="group" className="pyr-tree__children">
          {children.map((child) => (
            <FileTreeItem
              key={child.path}
              node={child}
              depth={depth + 1}
              selectedPath={selectedPath}
              expandedFolders={expandedFolders}
              onToggleFolder={onToggleFolder}
              onSelect={onSelect}
              onRequestRename={onRequestRename}
              onRequestDelete={onRequestDelete}
            />
          ))}
        </ul>
      ) : null}
    </li>
  );
}

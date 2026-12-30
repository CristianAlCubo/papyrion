import { create } from 'zustand';
import type { DocumentPayload, FileNode, ProjectSummary } from '@papyrion/shared';
import type { CreatedBoard } from '../lib/transport';
import { errorMessage, getTransport } from '../lib/transport';

const INTERNAL_SEGMENTS = new Set(['.papyrion', '.git']);

export function shouldHideNode(node: FileNode): boolean {
  return node.path.split('/').some((segment) => INTERNAL_SEGMENTS.has(segment));
}

export function filterInternalNodes(nodes: FileNode[]): FileNode[] {
  return nodes.filter((node) => !shouldHideNode(node)).map((node) =>
    node.kind === 'folder' && node.children
      ? { ...node, children: filterInternalNodes(node.children) }
      : node,
  );
}

export function sortFileNodes(nodes: FileNode[]): FileNode[] {
  return [...nodes].sort((a, b) => {
    const aFolder = a.kind === 'folder' ? 0 : 1;
    const bFolder = b.kind === 'folder' ? 0 : 1;
    if (aFolder !== bFolder) return aFolder - bFolder;
    const byName = a.name.toLowerCase().localeCompare(b.name.toLowerCase());
    return byName !== 0 ? byName : a.name.localeCompare(b.name);
  });
}

export function findFileNode(nodes: FileNode[], path: string): FileNode | null {
  for (const node of nodes) {
    if (node.path === path) return node;
    if (node.children) {
      const found = findFileNode(node.children, path);
      if (found) return found;
    }
  }
  return null;
}

function parentFolder(path: string): string {
  const idx = path.lastIndexOf('/');
  return idx === -1 ? '' : path.slice(0, idx);
}

export type CreateEntryKind = 'note' | 'board' | 'folder';

/** Entry being named inline in the explorer; `folder` is `''` at the root. */
export interface CreateDraft {
  kind: CreateEntryKind;
  folder: string;
}

export interface WorkspaceState {
  projects: ProjectSummary[];
  activeProject: ProjectSummary | null;
  tree: FileNode[];
  expandedFolders: Record<string, boolean>;
  selectedPath: string | null;
  /** Folder where new entries go; follows the last clicked entry. */
  activeFolder: string;
  draft: CreateDraft | null;
  loading: boolean;
  treeLoading: boolean;
  error: string | null;

  loadProjects: () => Promise<ProjectSummary[]>;
  activateProject: (project: ProjectSummary) => Promise<void>;
  createLocalProject: (name: string, rootPath: string) => Promise<ProjectSummary | null>;
  openLocalProject: (rootPath: string) => Promise<ProjectSummary | null>;
  removeProject: (projectId: string) => Promise<void>;
  refreshTree: () => Promise<void>;
  createFolder: (path: string) => Promise<FileNode | null>;
  createDocument: (path: string, title?: string) => Promise<DocumentPayload | null>;
  createNote: (folder: string, title: string) => Promise<DocumentPayload | null>;
  createBoard: (path: string) => Promise<CreatedBoard | null>;
  setActiveFolder: (path: string) => void;
  startDraft: (kind: CreateEntryKind, folder?: string) => void;
  cancelDraft: (draft: CreateDraft) => void;
  submitDraft: (draft: CreateDraft, name: string) => Promise<boolean>;
  renameOrMove: (
    fromPath: string,
    toPath: string,
    updateReferences: boolean,
  ) => Promise<string[] | null>;
  deleteEntry: (path: string) => Promise<boolean>;
  toggleFolder: (path: string) => void;
  expandFolder: (path: string) => void;
  collapseFolder: (path: string) => void;
  expandParents: (path: string) => void;
  selectPath: (path: string | null) => void;
  clearError: () => void;
  reset: () => void;
}

const initialState = {
  projects: [] as ProjectSummary[],
  activeProject: null as ProjectSummary | null,
  tree: [] as FileNode[],
  expandedFolders: {} as Record<string, boolean>,
  selectedPath: null as string | null,
  activeFolder: '',
  draft: null as CreateDraft | null,
  loading: false,
  treeLoading: false,
  error: null as string | null,
};

export const useWorkspaceStore = create<WorkspaceState>((set, get) => ({
  ...initialState,

  loadProjects: async () => {
    set({ loading: true, error: null });
    try {
      const projects = await getTransport().listProjects();
      set({ projects, loading: false });
      return projects;
    } catch (error) {
      set({ loading: false, error: errorMessage(error) });
      return [];
    }
  },

  activateProject: async (project) => {
    set({
      activeProject: project,
      tree: [],
      selectedPath: null,
      activeFolder: '',
      draft: null,
      expandedFolders: {},
      treeLoading: true,
      error: null,
    });
    try {
      const rawTree = await getTransport().listProjectTree(project.id);
      const tree = sortFileNodes(filterInternalNodes(rawTree));
      set({ tree, treeLoading: false });
    } catch (error) {
      set({ treeLoading: false, error: errorMessage(error) });
    }
  },

  createLocalProject: async (name, rootPath) => {
    set({ error: null, loading: true });
    try {
      const summary = await getTransport().createLocalProject(name, rootPath);
      const projects = await get().loadProjects();
      const inList = projects.some((p) => p.id === summary.id);
      if (!inList) set({ projects: [summary, ...get().projects] });
      await get().activateProject(summary);
      return summary;
    } catch (error) {
      set({ loading: false, error: errorMessage(error) });
      return null;
    }
  },

  openLocalProject: async (rootPath) => {
    set({ error: null, loading: true });
    try {
      const summary = await getTransport().openLocalProject(rootPath);
      const projects = await get().loadProjects();
      const inList = projects.some((p) => p.id === summary.id);
      if (!inList) set({ projects: [summary, ...get().projects] });
      await get().activateProject(summary);
      return summary;
    } catch (error) {
      set({ loading: false, error: errorMessage(error) });
      return null;
    }
  },

  removeProject: async (projectId) => {
    set({ error: null });
    try {
      await getTransport().removeProjectFromRegistry(projectId);
      const projects = get().projects.filter((p) => p.id !== projectId);
      const active = get().activeProject;
      if (active?.id === projectId) {
        set({
          projects,
          activeProject: null,
          tree: [],
          selectedPath: null,
          activeFolder: '',
          draft: null,
          expandedFolders: {},
        });
      } else {
        set({ projects });
      }
    } catch (error) {
      set({ error: errorMessage(error) });
    }
  },

  refreshTree: async () => {
    const project = get().activeProject;
    if (!project) return;
    set({ treeLoading: true });
    try {
      const rawTree = await getTransport().listProjectTree(project.id);
      set({ tree: sortFileNodes(filterInternalNodes(rawTree)), treeLoading: false });
    } catch (error) {
      set({ treeLoading: false, error: errorMessage(error) });
    }
  },

  createFolder: async (path) => {
    const project = get().activeProject;
    if (!project) return null;
    set({ error: null });
    try {
      const node = await getTransport().createFolder(project.id, path);
      const parent = parentFolder(node.path);
      const expanded = { ...get().expandedFolders };
      if (parent) expanded[parent] = true;
      expanded[node.path] = true;
      set({ expandedFolders: expanded });
      await get().refreshTree();
      return node;
    } catch (error) {
      set({ error: errorMessage(error) });
      return null;
    }
  },

  createDocument: async (path, title) => {
    const project = get().activeProject;
    if (!project) return null;
    set({ error: null });
    try {
      const payload = await getTransport().createDocument(project.id, path, title);
      get().expandParents(payload.path);
      await get().refreshTree();
      get().selectPath(payload.path);
      return payload;
    } catch (error) {
      set({ error: errorMessage(error) });
      return null;
    }
  },

  createNote: async (folder, title) => {
    const project = get().activeProject;
    if (!project) return null;
    set({ error: null });
    try {
      const payload = await getTransport().createNote(project.id, folder, title);
      get().expandParents(payload.path);
      await get().refreshTree();
      get().selectPath(payload.path);
      return payload;
    } catch (error) {
      set({ error: errorMessage(error) });
      return null;
    }
  },

  createBoard: async (path) => {
    const project = get().activeProject;
    if (!project) return null;
    set({ error: null });
    try {
      const board = await getTransport().createBoard(project.id, path);
      get().expandParents(board.path);
      await get().refreshTree();
      get().selectPath(board.path);
      return board;
    } catch (error) {
      set({ error: errorMessage(error) });
      return null;
    }
  },

  renameOrMove: async (fromPath, toPath, updateReferences) => {
    const project = get().activeProject;
    if (!project) return null;
    set({ error: null });
    try {
      const result = await getTransport().renameOrMoveEntry(
        project.id,
        fromPath,
        toPath,
        updateReferences,
      );
      await get().refreshTree();
      const selected = get().selectedPath;
      if (selected === fromPath || selected?.startsWith(`${fromPath}/`)) {
        set({ selectedPath: toPath + selected.slice(fromPath.length) });
      }
      const folder = get().activeFolder;
      if (folder === fromPath || folder.startsWith(`${fromPath}/`)) {
        set({ activeFolder: toPath + folder.slice(fromPath.length) });
      }
      // Re-map expanded folder state for moved folders.
      const expanded = { ...get().expandedFolders };
      for (const key of Object.keys(expanded)) {
        if (key === fromPath || key.startsWith(`${fromPath}/`)) {
          const remapped = toPath + key.slice(fromPath.length);
          expanded[remapped] = expanded[key] ?? false;
          delete expanded[key];
        }
      }
      set({ expandedFolders: expanded });
      return result.updatedReferencingFiles;
    } catch (error) {
      set({ error: errorMessage(error) });
      return null;
    }
  },

  deleteEntry: async (path) => {
    const project = get().activeProject;
    if (!project) return false;
    set({ error: null });
    try {
      await getTransport().deleteEntry(project.id, path);
      await get().refreshTree();
      const selected = get().selectedPath;
      if (selected === path || selected?.startsWith(`${path}/`)) {
        set({ selectedPath: null });
      }
      const folder = get().activeFolder;
      if (folder === path || folder.startsWith(`${path}/`)) {
        set({ activeFolder: parentFolder(path) });
      }
      return true;
    } catch (error) {
      set({ error: errorMessage(error) });
      return false;
    }
  },

  toggleFolder: (path) => {
    const expanded = { ...get().expandedFolders };
    expanded[path] = !expanded[path];
    set({ expandedFolders: expanded });
  },

  expandFolder: (path) => {
    set({ expandedFolders: { ...get().expandedFolders, [path]: true } });
  },

  collapseFolder: (path) => {
    const expanded = { ...get().expandedFolders };
    delete expanded[path];
    set({ expandedFolders: expanded });
  },

  expandParents: (path) => {
    const expanded = { ...get().expandedFolders };
    let parent = parentFolder(path);
    while (parent) {
      expanded[parent] = true;
      parent = parentFolder(parent);
    }
    set({ expandedFolders: expanded });
  },

  selectPath: (path) => {
    set(path ? { selectedPath: path, activeFolder: parentFolder(path) } : { selectedPath: path });
  },

  setActiveFolder: (path) => set({ activeFolder: path }),

  startDraft: (kind, folder) => {
    if (!get().activeProject) return;
    const target = folder ?? get().activeFolder;
    if (target) {
      get().expandParents(target);
      get().expandFolder(target);
    }
    set({ draft: { kind, folder: target }, activeFolder: target, error: null });
  },

  // A newer draft may have replaced this one while it was being submitted.
  cancelDraft: (draft) => {
    if (get().draft === draft) set({ draft: null });
  },

  submitDraft: async (draft, name) => {
    const trimmed = name.trim().replace(/^\/+|\/+$/g, '');
    if (!trimmed) return false;
    const path = draft.folder ? `${draft.folder}/${trimmed}` : trimmed;
    let created: unknown;
    if (draft.kind === 'note') {
      created = await get().createNote(draft.folder, name.trim());
    } else if (draft.kind === 'board') {
      created = await get().createBoard(
        path.toLowerCase().endsWith('.excalidraw') ? path : `${path}.excalidraw`,
      );
    } else {
      const folder = await get().createFolder(path);
      if (folder) {
        get().expandParents(folder.path);
        set({ activeFolder: folder.path });
      }
      created = folder;
    }
    if (created === null) return false;
    get().cancelDraft(draft);
    return true;
  },

  clearError: () => set({ error: null }),

  reset: () => set({ ...initialState }),
}));

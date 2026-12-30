import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocumentPayload, FileNode, ProjectSummary } from '@papyrion/shared';
import { useWorkspaceStore } from './useWorkspaceStore';
import { resetTransport, setTransport } from '../lib/transport';
import { createMockTransport } from '../test/mockTransport';

const project: ProjectSummary = {
  id: 'p1',
  name: 'Test Project',
  mode: 'local',
  rootPath: '/tmp/test-project',
  createdAt: '2026-01-01T00:00:00Z',
  lastOpenedAt: '2026-01-02T00:00:00Z',
};

function makeDoc(path: string, title: string): DocumentPayload {
  return {
    projectId: 'p1',
    path,
    rawContent: `---\ntitle: ${title}\n---\n\nBody`,
    bodyContent: '\nBody',
    metadata: { title, tags: [], customFields: [] },
    sha256: 'sha-1',
    modifiedAt: '2026-01-02T00:00:00Z',
    sizeBytes: 20,
  };
}

describe('useWorkspaceStore', () => {
  beforeEach(() => {
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  it('loads projects through the transport and activates a project tree', async () => {
    const tree: FileNode[] = [
      { name: 'README.md', path: 'README.md', kind: 'markdown' },
      {
        name: 'Notes',
        path: 'Notes',
        kind: 'folder',
        children: [{ name: 'Intro.md', path: 'Notes/Intro.md', kind: 'markdown' }],
      },
    ];
    const listProjects = vi.fn(async () => [project]);
    const listProjectTree = vi.fn(async () => tree);
    setTransport(createMockTransport({ listProjects, listProjectTree }));

    const projects = await useWorkspaceStore.getState().loadProjects();
    expect(projects).toHaveLength(1);
    expect(useWorkspaceStore.getState().projects[0]?.name).toBe('Test Project');
    expect(useWorkspaceStore.getState().loading).toBe(false);

    await useWorkspaceStore.getState().activateProject(project);
    const state = useWorkspaceStore.getState();
    expect(state.activeProject?.id).toBe('p1');
    // Folders sorted before files, alphabetically.
    expect(state.tree.map((n) => n.name)).toEqual(['Notes', 'README.md']);
    expect(listProjectTree).toHaveBeenCalledWith('p1');
  });

  it('creates a folder and note, refreshing the tree and selecting the new note', async () => {
    let tree: FileNode[] = [
      { name: 'Notes', path: 'Notes', kind: 'folder', children: [] },
      {
        name: '.papyrion',
        path: '.papyrion',
        kind: 'folder',
        children: [{ name: 'config.json', path: '.papyrion/config.json', kind: 'other' }],
      },
    ];
    const listProjects = vi.fn(async () => [project]);
    const listProjectTree = vi.fn(async () => tree);
    const createLocalProject = vi.fn(async () => project);
    const createFolder = vi.fn(async (_projectId: string, path: string): Promise<FileNode> => {
      const node: FileNode = { name: 'Sub', path, kind: 'folder', children: [] };
      tree = tree.map((n) =>
        n.path === 'Notes' ? { ...n, children: [...(n.children ?? []), node] } : n,
      );
      return node;
    });
    const createDocument = vi.fn(async (_projectId: string, path: string): Promise<DocumentPayload> => {
      const payload = makeDoc(path, 'New Note');
      tree = tree.map((n) =>
        n.path === 'Notes'
          ? {
              ...n,
              children: [
                ...(n.children ?? []),
                { name: 'New Note.md', path, kind: 'markdown' as const },
              ],
            }
          : n,
      );
      return payload;
    });

    setTransport(
      createMockTransport({
        listProjects,
        listProjectTree,
        createLocalProject,
        createFolder,
        createDocument,
      }),
    );

    const created = await useWorkspaceStore.getState().createLocalProject('Test Project', '/tmp/test-project');
    expect(created?.id).toBe('p1');
    expect(createLocalProject).toHaveBeenCalledWith('Test Project', '/tmp/test-project');
    // Internal .papyrion nodes are filtered from the public tree.
    expect(useWorkspaceStore.getState().tree.some((n) => n.path === '.papyrion')).toBe(false);

    const folder = await useWorkspaceStore.getState().createFolder('Notes/Sub');
    expect(folder?.path).toBe('Notes/Sub');
    expect(useWorkspaceStore.getState().expandedFolders['Notes/Sub']).toBe(true);
    expect(useWorkspaceStore.getState().expandedFolders['Notes']).toBe(true);

    const note = await useWorkspaceStore.getState().createDocument('Notes/New Note.md', 'New Note');
    expect(note?.path).toBe('Notes/New Note.md');
    expect(useWorkspaceStore.getState().selectedPath).toBe('Notes/New Note.md');
    const notesFolder = useWorkspaceStore.getState().tree.find((n) => n.path === 'Notes');
    expect(notesFolder?.children?.some((n) => n.path === 'Notes/New Note.md')).toBe(true);
  });

  it('handles transport failures gracefully without throwing', async () => {
    const listProjects = vi.fn(async () => {
      throw { code: 'STORAGE_IO_ERROR', message: 'disk unavailable', retryable: true };
    });
    setTransport(createMockTransport({ listProjects }));

    const projects = await useWorkspaceStore.getState().loadProjects();
    expect(projects).toEqual([]);
    expect(useWorkspaceStore.getState().projects).toEqual([]);
    expect(useWorkspaceStore.getState().error).toBe('disk unavailable');
    expect(useWorkspaceStore.getState().loading).toBe(false);
  });

  it('handles folder creation failure gracefully when a project is active', async () => {
    const createFolder = vi.fn(async () => {
      throw new Error('folder already exists');
    });
    setTransport(createMockTransport({ createFolder }));
    useWorkspaceStore.setState({ activeProject: project });

    const result = await useWorkspaceStore.getState().createFolder('Notes/Existing');
    expect(result).toBeNull();
    expect(useWorkspaceStore.getState().error).toBe('folder already exists');
  });
});

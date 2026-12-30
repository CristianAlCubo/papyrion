import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentPayload, FileNode, ProjectSummary } from '@papyrion/shared';
import { Sidebar } from '../layout/Sidebar';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const project: ProjectSummary = {
  id: 'p1',
  name: 'Test',
  mode: 'local',
  rootPath: '/tmp/test',
  createdAt: '2026-01-01T00:00:00Z',
};

const tree: FileNode[] = [
  {
    name: 'Research',
    path: 'Research',
    kind: 'folder',
    children: [{ name: 'a.md', path: 'Research/a.md', kind: 'markdown' }],
  },
];

function setup() {
  const createNote = vi.fn(
    async (projectId: string, folder: string, title: string): Promise<DocumentPayload> => ({
      projectId,
      path: `${folder ? `${folder}/` : ''}my_note.md`,
      rawContent: '',
      bodyContent: '',
      metadata: { title, tags: [], customFields: [] },
      sha256: 'x',
      modifiedAt: '2026-01-01T00:00:00Z',
      sizeBytes: 0,
    }),
  );
  const createFolder = vi.fn(
    async (_id: string, path: string): Promise<FileNode> => ({ name: path, path, kind: 'folder' }),
  );
  const createBoard = vi.fn(async (_id: string, path: string) => ({ path, content: '', sha256: '' }));
  setTransport(
    createMockTransport({
      createNote,
      createFolder,
      createBoard,
      listProjectTree: vi.fn(async () => tree),
      listMetadataFacets: vi.fn(async () => ({ tags: [], statuses: [], customKeys: [] })),
    }),
  );
  render(<Sidebar />);
  return { createNote, createFolder, createBoard };
}

describe('inline creation in the explorer', () => {
  beforeEach(() => {
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    useWorkspaceStore.getState().reset();
    useWorkspaceStore.setState({ projects: [project], activeProject: project, tree });
  });
  afterEach(() => {
    cleanup();
    resetTransport();
    useWorkspaceStore.getState().reset();
  });

  it('asks only for a title and creates the note once at the root', async () => {
    const { createNote } = setup();
    fireEvent.click(screen.getByLabelText('New Note'));
    const input = screen.getByLabelText('Note title');
    fireEvent.change(input, { target: { value: 'My Note' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.blur(input);
    await waitFor(() => expect(screen.queryByLabelText('Note title')).not.toBeInTheDocument());
    expect(createNote).toHaveBeenCalledTimes(1);
    expect(createNote).toHaveBeenCalledWith('p1', '', 'My Note');
    expect(useWorkspaceStore.getState().selectedPath).toBe('my_note.md');
  });

  it('creates inside a folder from its row and from the toolbar once selected', async () => {
    const { createNote, createFolder } = setup();
    fireEvent.click(screen.getByLabelText('New note in Research'));
    fireEvent.change(screen.getByLabelText('Note title'), { target: { value: 'Deep' } });
    fireEvent.keyDown(screen.getByLabelText('Note title'), { key: 'Enter' });
    await waitFor(() => expect(createNote).toHaveBeenCalledWith('p1', 'Research', 'Deep'));

    await waitFor(() => expect(useWorkspaceStore.getState().draft).toBeNull());
    fireEvent.click(screen.getByLabelText('New Folder'));
    fireEvent.change(screen.getByLabelText('Folder name'), { target: { value: 'Sub' } });
    fireEvent.keyDown(screen.getByLabelText('Folder name'), { key: 'Enter' });
    await waitFor(() => expect(createFolder).toHaveBeenCalledWith('p1', 'Research/Sub'));
    await waitFor(() => expect(useWorkspaceStore.getState().activeFolder).toBe('Research/Sub'));
  });

  it('adds the board extension even when the name contains a dot', async () => {
    const { createBoard } = setup();
    fireEvent.click(screen.getByLabelText('New Whiteboard'));
    fireEvent.change(screen.getByLabelText('Whiteboard name'), { target: { value: 'Plan v1.2' } });
    fireEvent.keyDown(screen.getByLabelText('Whiteboard name'), { key: 'Enter' });
    await waitFor(() => expect(createBoard).toHaveBeenCalledWith('p1', 'Plan v1.2.excalidraw'));
  });

  it('cancels with Escape or an empty blur, and keeps the text after an error', async () => {
    const { createNote } = setup();
    fireEvent.click(screen.getByLabelText('New Note'));
    fireEvent.change(screen.getByLabelText('Note title'), { target: { value: 'Nope' } });
    fireEvent.keyDown(screen.getByLabelText('Note title'), { key: 'Escape' });
    expect(screen.queryByLabelText('Note title')).not.toBeInTheDocument();

    fireEvent.click(screen.getByLabelText('New Note'));
    fireEvent.blur(screen.getByLabelText('Note title'));
    expect(screen.queryByLabelText('Note title')).not.toBeInTheDocument();
    expect(createNote).not.toHaveBeenCalled();

    createNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.click(screen.getByLabelText('New Note'));
    fireEvent.change(screen.getByLabelText('Note title'), { target: { value: 'Keep me' } });
    fireEvent.keyDown(screen.getByLabelText('Note title'), { key: 'Enter' });
    await waitFor(() => expect(screen.getByLabelText('Note title')).toBeInvalid());
    expect(screen.getByLabelText('Note title')).toHaveValue('Keep me');
  });
});

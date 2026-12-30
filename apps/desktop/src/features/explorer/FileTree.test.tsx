import { beforeEach, describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import type { FileNode, ProjectSummary } from '@papyrion/shared';
import { FileTree } from './FileTree';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';

const project: ProjectSummary = {
  id: 'p1',
  name: 'Test Project',
  mode: 'local',
  rootPath: '/tmp/test-project',
  createdAt: '2026-01-01T00:00:00Z',
};

const tree: FileNode[] = [
  {
    name: 'Notes',
    path: 'Notes',
    kind: 'folder',
    children: [
      { name: 'Intro.md', path: 'Notes/Intro.md', kind: 'markdown' },
      { name: 'Architecture.md', path: 'Notes/Architecture.md', kind: 'markdown' },
      {
        name: 'Sub',
        path: 'Notes/Sub',
        kind: 'folder',
        children: [{ name: 'Deep.md', path: 'Notes/Sub/Deep.md', kind: 'markdown' }],
      },
    ],
  },
  { name: 'Boards', path: 'Boards', kind: 'folder', children: [] },
  { name: 'README.md', path: 'README.md', kind: 'markdown' },
  { name: '.papyrion', path: '.papyrion', kind: 'folder', children: [] },
];

describe('FileTree', () => {
  beforeEach(() => {
    useWorkspaceStore.getState().reset();
    useWorkspaceStore.setState({
      projects: [project],
      activeProject: project,
      tree,
      expandedFolders: {},
      selectedPath: null,
    });
  });

  it('renders top-level folders/files and keeps nested children collapsed initially', () => {
    render(<FileTree />);
    expect(screen.getByText('Notes')).toBeInTheDocument();
    expect(screen.getByText('Boards')).toBeInTheDocument();
    expect(screen.getByText('README.md')).toBeInTheDocument();
    expect(screen.queryByText('Intro.md')).not.toBeInTheDocument();
    expect(screen.queryByText('.papyrion')).not.toBeInTheDocument();
    expect(screen.queryByText('Deep.md')).not.toBeInTheDocument();
  });

  it('expands and collapses folders', () => {
    render(<FileTree />);
    fireEvent.click(screen.getByText('Notes'));
    expect(screen.getByText('Intro.md')).toBeInTheDocument();
    expect(screen.getByText('Sub')).toBeInTheDocument();
    expect(screen.queryByText('Deep.md')).not.toBeInTheDocument();

    fireEvent.click(screen.getByText('Sub'));
    expect(screen.getByText('Deep.md')).toBeInTheDocument();

    fireEvent.click(screen.getByText('Notes'));
    expect(screen.queryByText('Intro.md')).not.toBeInTheDocument();
  });

  it('selects a document when clicked', () => {
    render(<FileTree />);
    fireEvent.click(screen.getByText('Notes'));
    fireEvent.click(screen.getByText('Intro.md'));
    expect(useWorkspaceStore.getState().selectedPath).toBe('Notes/Intro.md');

    const treeItem = screen.getByText('Intro.md').closest('[role="treeitem"]');
    expect(treeItem).toHaveAttribute('aria-selected', 'true');
  });
});

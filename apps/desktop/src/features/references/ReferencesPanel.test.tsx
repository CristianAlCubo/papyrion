import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { DocumentPayload, FileNode, ProjectSummary } from '@papyrion/shared';
import { ReferencesPanel } from './ReferencesPanel';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const PROJECT: ProjectSummary = {
  id: 'p1',
  name: 'Test Project',
  mode: 'local',
  rootPath: '/tmp/p1',
  createdAt: '2026-01-01T00:00:00Z',
};

const TREE: FileNode[] = [
  {
    name: 'Notes',
    path: 'Notes',
    kind: 'folder',
    children: [
      { name: 'Draft.md', path: 'Notes/Draft.md', kind: 'markdown' },
      { name: 'Other.md', path: 'Notes/Other.md', kind: 'markdown' },
    ],
  },
];

function makeDoc(path: string, title: string): DocumentPayload {
  const raw = `---\ntitle: ${title}\n---\n\nBody of ${title}`;
  return {
    projectId: 'p1',
    path,
    rawContent: raw,
    bodyContent: `\nBody of ${title}`,
    metadata: { title, tags: [], customFields: [] },
    sha256: `sha-${path}`,
    modifiedAt: '2026-01-02T00:00:00Z',
    sizeBytes: raw.length,
  };
}

async function setup(options: { broken?: boolean } = {}) {
  useDocumentStore.getState().reset();
  useWorkspaceStore.getState().reset();
  useWorkspaceStore.setState({ activeProject: PROJECT, projects: [PROJECT], tree: TREE });

  const readDocument = vi.fn(async (_projectId: string, path: string) => {
    return path === 'Notes/Other.md'
      ? makeDoc(path, 'Other Note')
      : makeDoc(path, 'Draft');
  });
  const getDocumentLinks = vi.fn(async () => ({
    outgoing: [
      {
        rawText: '[[Missing Note]]',
        line: 7,
        isEmbed: false,
        isBroken: true,
      },
      {
        rawText: '[[Notes/Other.md|Other Note]]',
        targetPath: 'Notes/Other.md',
        line: 2,
        isEmbed: false,
        isBroken: false,
      },
    ],
    backlinks: [
      {
        sourcePath: 'Notes/Other.md',
        sourceTitle: 'Other Note',
        line: 4,
        excerpt: 'See [[Notes/Draft.md]] for details about the draft.',
      },
    ],
  }));
  const listBrokenLinks = vi.fn(async () =>
    options.broken
      ? [
          {
            sourcePath: 'Notes/Draft.md',
            sourceTitle: 'Draft',
            rawText: '[[Missing Note]]',
            line: 7,
          },
        ]
      : [],
  );
  const createDocument = vi.fn(async (_projectId: string, path: string, title?: string) =>
    makeDoc(path, title ?? 'Missing Note'),
  );
  const listProjectTree = vi.fn(async () => TREE);

  setTransport(
    createMockTransport({
      readDocument,
      getDocumentLinks,
      listBrokenLinks,
      createDocument,
      listProjectTree,
    }),
  );

  await useDocumentStore.getState().openDocument('p1', 'Notes/Draft.md');
  return { readDocument, getDocumentLinks, listBrokenLinks, createDocument, listProjectTree };
}

describe('ReferencesPanel', () => {
  beforeEach(() => {
    resetTransport();
  });

  afterEach(() => {
    useDocumentStore.getState().reset();
    useWorkspaceStore.getState().reset();
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  it('renders backlinks with highlighted excerpts and navigates on click', async () => {
    const { readDocument } = await setup({ broken: true });
    render(<ReferencesPanel />);

    await waitFor(() => expect(screen.getByText('Other Note')).toBeInTheDocument());
    expect(screen.getByText(/for details about the draft/)).toBeInTheDocument();
    expect(screen.getByText('[[Notes/Draft.md]]')).toBeInTheDocument();
    expect(document.querySelector('.pyr-ref-excerpt__mark')).not.toBeNull();

    // Outgoing links show resolved and broken inline.
    expect(screen.getByText('[[Notes/Other.md|Other Note]]')).toBeInTheDocument();
    expect(screen.getByText('Broken')).toBeInTheDocument();

    const backlinks = screen.getByRole('region', { name: 'Backlinks' });
    fireEvent.click(within(backlinks).getByRole('button', { name: /Other Note/ }));
    await waitFor(() =>
      expect(readDocument).toHaveBeenCalledWith('p1', 'Notes/Other.md'),
    );
    await waitFor(() =>
      expect(useDocumentStore.getState().path).toBe('Notes/Other.md'),
    );
    expect(useWorkspaceStore.getState().selectedPath).toBe('Notes/Other.md');
  });

  it('renders project broken links with a Create Missing Note action', async () => {
    const { createDocument, listProjectTree, getDocumentLinks } = await setup({ broken: true });
    render(<ReferencesPanel />);

    await waitFor(() =>
      expect(screen.getByText('Project Broken Links')).toBeInTheDocument(),
    );
    const createButton = await screen.findByRole('button', { name: /Create Missing Note/i });
    const callsBefore = getDocumentLinks.mock.calls.length;
    fireEvent.click(createButton);

    await waitFor(() =>
      expect(createDocument).toHaveBeenCalledWith(
        'p1',
        'Notes/Missing Note.md',
        'Missing Note',
      ),
    );
    await waitFor(() => expect(listProjectTree).toHaveBeenCalledWith('p1'));
    await waitFor(() =>
      expect(getDocumentLinks.mock.calls.length).toBeGreaterThan(callsBefore),
    );
  });
});

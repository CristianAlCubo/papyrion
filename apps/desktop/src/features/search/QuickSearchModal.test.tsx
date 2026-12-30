import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentPayload, ProjectSummary, SearchHit, SearchQuery } from '@papyrion/shared';
import { QuickSearchModal } from './QuickSearchModal';
import { useSearchStore } from '../../stores/useSearchStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const PROJECT_A: ProjectSummary = {
  id: 'p1',
  name: 'Alpha',
  mode: 'local',
  rootPath: '/tmp/p1',
  createdAt: '2026-01-01T00:00:00Z',
};
const PROJECT_B: ProjectSummary = {
  id: 'p2',
  name: 'Beta',
  mode: 'local',
  rootPath: '/tmp/p2',
  createdAt: '2026-01-01T00:00:00Z',
};

function makeHit(overrides: Partial<SearchHit>): SearchHit {
  return {
    projectId: 'p1',
    projectName: 'Alpha',
    path: 'Notes/Architecture.md',
    title: 'Architecture',
    excerpt: 'Notes about architecture and design.',
    tags: ['design'],
    status: 'draft',
    score: 4.2,
    matchedIn: ['title', 'content'],
    ...overrides,
  };
}

function makeDoc(path: string, title: string, projectId = 'p1'): DocumentPayload {
  const raw = `---\ntitle: ${title}\n---\n\nBody`;
  return {
    projectId,
    path,
    rawContent: raw,
    bodyContent: '\nBody',
    metadata: { title, tags: [], customFields: [] },
    sha256: `sha-${path}`,
    modifiedAt: '2026-01-02T00:00:00Z',
    sizeBytes: raw.length,
  };
}

function setupTransport(overrides: Partial<Parameters<typeof createMockTransport>[0]> = {}) {
  const searchDocuments = vi.fn(async (_query: SearchQuery): Promise<SearchHit[]> => [
    makeHit({ path: 'Notes/Architecture.md', title: 'Architecture' }),
    makeHit({
      path: 'Notes/Search.md',
      title: 'Search Design',
      excerpt: 'Incremental search results.',
      score: 3.1,
      matchedIn: ['content'],
    }),
  ]);
  const readDocument = vi.fn(async (_projectId: string, path: string) =>
    makeDoc(path, path.includes('Search') ? 'Search Design' : 'Architecture'),
  );
  const listMetadataFacets = vi.fn(async () => ({
    tags: ['rust', 'design'],
    statuses: ['draft', 'published'],
    customKeys: ['author'],
  }));
  const listProjectTree = vi.fn(async () => []);
  const transport = createMockTransport({
    searchDocuments,
    readDocument,
    listMetadataFacets,
    listProjectTree,
    ...overrides,
  });
  setTransport(transport);
  return { searchDocuments, readDocument, listMetadataFacets, listProjectTree };
}

async function openSearch(scope: 'project' | 'all' = 'project') {
  useSearchStore.getState().openModal(scope);
  render(<QuickSearchModal />);
  await screen.findByRole('dialog', { name: 'Quick search' });
}

describe('QuickSearchModal', () => {
  beforeEach(() => {
    useSearchStore.getState().reset();
    useDocumentStore.getState().reset();
    useWorkspaceStore.getState().reset();
    useWorkspaceStore.setState({
      projects: [PROJECT_A, PROJECT_B],
      activeProject: PROJECT_A,
      tree: [],
    });
    resetTransport();
  });

  afterEach(() => {
    useSearchStore.getState().reset();
    useDocumentStore.getState().reset();
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  it('debounces incremental search at 120ms and renders matched snippets', async () => {
    const { searchDocuments } = setupTransport();
    await openSearch('project');

    const input = screen.getByLabelText('Search notes');
    fireEvent.change(input, { target: { value: 'arch' } });
    expect(searchDocuments).not.toHaveBeenCalled();

    await waitFor(
      () => {
        expect(searchDocuments).toHaveBeenCalledTimes(1);
      },
      { timeout: 1000 },
    );
    expect(searchDocuments.mock.calls[0]?.[0]).toMatchObject({
      text: 'arch',
      filter: { projectIds: ['p1'] },
    });
    expect(await screen.findByText('Architecture')).toBeInTheDocument();
    expect(screen.getByText('Search Design')).toBeInTheDocument();
    expect(screen.getAllByText('content').length).toBeGreaterThan(0);
  });

  it('navigates results with ArrowDown and Enter', async () => {
    const { readDocument } = setupTransport();
    await openSearch('project');

    const input = screen.getByLabelText('Search notes');
    fireEvent.change(input, { target: { value: 'search' } });
    await screen.findByText('Search Design');

    fireEvent.keyDown(input, { key: 'ArrowDown' });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() =>
      expect(readDocument).toHaveBeenCalledWith('p1', 'Notes/Search.md'),
    );
    await waitFor(() =>
      expect(useDocumentStore.getState().path).toBe('Notes/Search.md'),
    );
    expect(useWorkspaceStore.getState().selectedPath).toBe('Notes/Search.md');
    expect(useSearchStore.getState().open).toBe(false);
  });

  it('switches scope between Current Project and All Projects', async () => {
    const scopedSearch = vi.fn(async (_query: SearchQuery): Promise<SearchHit[]> => [
      makeHit({ projectId: 'p1', projectName: 'Alpha' }),
      makeHit({
        projectId: 'p2',
        projectName: 'Beta',
        path: 'Notes/Beta.md',
        title: 'Beta Note',
      }),
    ]);
    setupTransport({ searchDocuments: scopedSearch });
    await openSearch('project');

    fireEvent.change(screen.getByLabelText('Search notes'), { target: { value: 'note' } });
    await waitFor(() => expect(scopedSearch).toHaveBeenCalled(), { timeout: 1000 });
    expect(scopedSearch.mock.calls[0]?.[0]?.filter?.projectIds).toEqual(['p1']);

    fireEvent.click(screen.getByRole('button', { name: 'All Projects' }));
    await waitFor(
      () => {
        const lastCall = scopedSearch.mock.calls[scopedSearch.mock.calls.length - 1];
        expect(lastCall?.[0]?.filter?.projectIds).toEqual(['*']);
      },
      { timeout: 1000 },
    );
    expect(await screen.findByText('Beta Note')).toBeInTheDocument();
    expect(screen.getAllByText('Beta').length).toBeGreaterThan(0);
  });

  it('filters by metadata tag and status even with empty text', async () => {
    const { searchDocuments } = setupTransport();
    await openSearch('project');

    const tagSelect = screen.getByLabelText('Tag filter');
    await waitFor(() => expect(screen.getByRole('option', { name: 'rust' })).toBeInTheDocument());
    fireEvent.change(tagSelect, { target: { value: 'rust' } });

    await waitFor(() => {
      const lastCall = searchDocuments.mock.calls[searchDocuments.mock.calls.length - 1];
      expect(lastCall?.[0]).toMatchObject({
        text: '',
        filter: { projectIds: ['p1'], tags: ['rust'] },
      });
    });

    const statusSelect = screen.getByLabelText('Status filter');
    fireEvent.change(statusSelect, { target: { value: 'published' } });

    await waitFor(() => {
      const lastCall = searchDocuments.mock.calls[searchDocuments.mock.calls.length - 1];
      expect(lastCall?.[0]).toMatchObject({
        text: '',
        filter: { projectIds: ['p1'], tags: ['rust'], status: 'published' },
      });
    });
  });
});

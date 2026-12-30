import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentMetadata, DocumentPayload, FrontmatterPatch } from '@papyrion/shared';
import { DocumentPropertiesHeader } from './DocumentPropertiesHeader';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

function seed(metadata: DocumentMetadata) {
  const raw = '---\ntitle: Demo\n---\n\nBody';
  const payload: DocumentPayload = {
    projectId: 'p1',
    path: 'Notes/Demo.md',
    rawContent: raw,
    bodyContent: 'Body',
    metadata,
    sha256: 'sha-1',
    modifiedAt: '2026-01-01T00:00:00Z',
    sizeBytes: raw.length,
  };
  useDocumentStore.setState({
    activeDocument: payload,
    projectId: 'p1',
    path: 'Notes/Demo.md',
    rawContent: raw,
    bodyContent: 'Body',
    metadata,
    savedContent: raw,
    savedSha256: 'sha-1',
    saveStatus: 'saved',
  });
}

describe('DocumentPropertiesHeader', () => {
  beforeEach(() => {
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    cleanup();
    useDocumentStore.getState().reset();
    resetTransport();
  });

  it('edits status and tags without touching unknown custom properties', async () => {
    const metadata: DocumentMetadata = {
      title: 'Demo',
      description: 'Summary',
      created: '2026-12-01',
      updated: '2026-12-18',
      status: 'draft',
      tags: ['alpha'],
      customFields: [
        ['author', 'Ada'],
        ['score', 42],
      ],
    };
    seed(metadata);
    const patchDocumentFrontmatter = vi.fn(async (rawContent: string, patch: FrontmatterPatch) => ({
      rawContent,
      bodyContent: 'Body',
      metadata,
    }));
    setTransport(createMockTransport({ patchDocumentFrontmatter }));

    render(<DocumentPropertiesHeader />);
    expect(screen.getByLabelText('Document title')).toHaveValue('Demo');
    expect(screen.getByLabelText('Created date')).toHaveValue('2026-12-01');
    expect(screen.getByLabelText('Updated date')).toHaveValue('2026-12-18');

    fireEvent.change(screen.getByLabelText('Document status'), {
      target: { value: 'published' },
    });
    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(1));
    let [, patch] = patchDocumentFrontmatter.mock.calls[0] as [string, FrontmatterPatch];
    expect(patch.set).toEqual([['status', 'published']]);
    expect(patch.remove).toEqual([]);

    const addTag = screen.getByLabelText('Add tag');
    fireEvent.change(addTag, { target: { value: 'beta' } });
    fireEvent.keyDown(addTag, { key: 'Enter' });
    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(2));
    [, patch] = patchDocumentFrontmatter.mock.calls[1] as [string, FrontmatterPatch];
    expect(patch.set).toEqual([['tags', ['alpha', 'beta']]]);
    expect(patch.remove).toEqual([]);
  });

  it('does not render when there is no metadata and force is false', () => {
    seed({ tags: [], customFields: [] });
    const { container } = render(<DocumentPropertiesHeader />);
    expect(container.firstChild).toBeNull();
  });
});

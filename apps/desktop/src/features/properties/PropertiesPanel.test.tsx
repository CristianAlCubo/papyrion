import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentMetadata, DocumentPayload, FrontmatterPatch, FrontmatterValue } from '@papyrion/shared';
import { PropertiesPanel } from './PropertiesPanel';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

function makePayload(metadata: DocumentMetadata): DocumentPayload {
  const raw = '---\ntitle: Old Title\n---\n\nBody text';
  return {
    projectId: 'p1',
    path: 'Notes/Report.md',
    rawContent: raw,
    bodyContent: '\nBody text',
    metadata,
    sha256: 'sha-1',
    modifiedAt: '2026-01-01T00:00:00Z',
    sizeBytes: raw.length,
  };
}

function applyPatchToMetadata(
  base: DocumentMetadata,
  patch: FrontmatterPatch,
): DocumentMetadata {
  const next: DocumentMetadata = {
    ...base,
    tags: [...base.tags],
    customFields: base.customFields.map(([k, v]) => [k, v] as [string, FrontmatterValue]),
  };
  for (const [key, value] of patch.set) {
    if (key === 'title') next.title = String(value);
    else if (key === 'description') next.description = String(value);
    else if (key === 'status') next.status = String(value);
    else if (key === 'tags' && Array.isArray(value)) {
      next.tags = value.map((item) => String(item));
    } else if (key === 'created') next.created = String(value);
    else if (key === 'updated') next.updated = String(value);
    else {
      const idx = next.customFields.findIndex(([k]) => k === key);
      if (idx >= 0) next.customFields[idx] = [key, value];
      else next.customFields.push([key, value]);
    }
  }
  const toRemove = new Set(patch.remove);
  next.customFields = next.customFields.filter(([key]) => !toRemove.has(key));
  return next;
}

async function openWithMetadata(metadata: DocumentMetadata) {
  const payload = makePayload(metadata);
  const patchDocumentFrontmatter = vi.fn(
    async (rawContent: string, patch: FrontmatterPatch) => {
      const nextMetadata = applyPatchToMetadata(payload.metadata, patch);
      return {
        rawContent: `${rawContent}\n`,
        bodyContent: payload.bodyContent,
        metadata: nextMetadata,
      };
    },
  );
  const listMetadataFacets = vi.fn(async () => ({
    tags: ['existing', 'project-x'],
    statuses: ['draft', 'review'],
    customKeys: ['author', 'custom_score'],
  }));
  setTransport(
    createMockTransport({
      readDocument: vi.fn(async () => payload),
      patchDocumentFrontmatter,
      listMetadataFacets,
    }),
  );
  await useDocumentStore.getState().openDocument('p1', payload.path);
  return { payload, patchDocumentFrontmatter, listMetadataFacets };
}

describe('PropertiesPanel', () => {
  beforeEach(() => {
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    useDocumentStore.getState().reset();
    resetTransport();
  });

  it('renders standard fields and unknown custom fields, and dispatches minimal patches', async () => {
    const { patchDocumentFrontmatter } = await openWithMetadata({
      title: 'Old Title',
      description: 'A description',
      status: 'draft',
      tags: ['existing'],
      created: '2026-01-01',
      updated: '2026-01-02',
      customFields: [
        ['author', 'Ada Lovelace'],
        ['custom_score', 42],
      ],
    });

    render(<PropertiesPanel />);

    expect(screen.getByLabelText('Title')).toHaveValue('Old Title');
    expect(screen.getByLabelText('Description')).toHaveValue('A description');
    expect(screen.getByLabelText('Status')).toHaveValue('draft');
    expect(screen.getByText('existing')).toBeInTheDocument();
    expect(screen.getByText('author')).toBeInTheDocument();
    expect(screen.getByDisplayValue('Ada Lovelace')).toBeInTheDocument();
    expect(screen.getByText('custom_score')).toBeInTheDocument();
    expect(screen.getByDisplayValue('42')).toBeInTheDocument();

    // Editing title dispatches a patch containing only the title key.
    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'New Title' } });
    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(1));
    let [, patch] = patchDocumentFrontmatter.mock.calls[0] as [string, FrontmatterPatch];
    expect(patch.set).toEqual([['title', 'New Title']]);
    expect(patch.remove).toEqual([]);

    // Adding a tag dispatches only the tags key and never removes unknown fields.
    const tagInput = screen.getByLabelText('Add tag');
    fireEvent.change(tagInput, { target: { value: 'rust' } });
    fireEvent.keyDown(tagInput, { key: 'Enter' });
    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(2));
    [, patch] = patchDocumentFrontmatter.mock.calls[1] as [string, FrontmatterPatch];
    expect(patch.set).toEqual([['tags', ['existing', 'rust']]]);
    expect(patch.remove).toEqual([]);

    const touchedKeys = [
      ...patch.set.map(([key]) => key),
      ...patch.remove,
    ];
    expect(touchedKeys).not.toContain('author');
    expect(touchedKeys).not.toContain('custom_score');

    // Unknown custom fields remain visible after edits.
    await waitFor(() => expect(screen.getByText('author')).toBeInTheDocument());
    expect(screen.getByText('custom_score')).toBeInTheDocument();

    // Removing a custom property removes only that key.
    fireEvent.click(screen.getByLabelText('Delete property author'));
    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(3));
    const [, removePatch] = patchDocumentFrontmatter.mock.calls[2] as [string, FrontmatterPatch];
    expect(removePatch.set).toEqual([]);
    expect(removePatch.remove).toEqual(['author']);
  });

  it('shows a warning banner and disables editing when frontmatter has a parse error', async () => {
    const { patchDocumentFrontmatter } = await openWithMetadata({
      tags: [],
      customFields: [],
      parseError: 'invalid YAML: unexpected token',
    });

    render(<PropertiesPanel />);

    expect(
      screen.getByText(
        'YAML frontmatter has a syntax error — fix it in Editing Mode before using the Properties panel',
      ),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Title')).toBeDisabled();
    expect(screen.getByLabelText('Add tag')).toBeDisabled();
    expect(screen.getByRole('button', { name: /Add Property/i })).toBeDisabled();

    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'Should not apply' } });
    await Promise.resolve();
    expect(patchDocumentFrontmatter).not.toHaveBeenCalled();
  });
});

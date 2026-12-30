import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { DocumentMetadata, DocumentPayload, FrontmatterPatch, ReadingPreferences } from '@papyrion/shared';
import { MarkdownReader } from './MarkdownReader';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

vi.mock('@excalidraw/excalidraw', async () => {
  const React = await import('react');
  return {
    exportToSvg: vi.fn(async () => document.createElementNS('http://www.w3.org/2000/svg', 'svg')),
    Excalidraw: () => React.createElement('div', null, 'Excalidraw'),
    serializeAsJSON: vi.fn(() => '{}'),
  };
});

const READING: ReadingPreferences = {
  fontFamily: 'source-serif-4',
  fontSizePx: 17,
  contentWidthPx: 740,
  lineHeight: 1.7,
  paragraphSpacingEm: 1.15,
  codeTheme: 'match-ui',
  codeFontSizePx: 14,
};

function makePayload(raw: string, metadata: DocumentMetadata): DocumentPayload {
  return {
    projectId: 'p1',
    path: 'Notes/Guide.md',
    rawContent: raw,
    bodyContent: raw,
    metadata,
    sha256: 'sha-1',
    modifiedAt: '2026-01-01T00:00:00Z',
    sizeBytes: raw.length,
  };
}

function seedActiveDocument(metadata: DocumentMetadata, raw = 'Body content') {
  const payload = makePayload(raw, metadata);
  useDocumentStore.setState({
    activeDocument: payload,
    projectId: 'p1',
    path: 'Notes/Guide.md',
    rawContent: raw,
    bodyContent: raw,
    metadata,
    savedContent: raw,
    savedSha256: 'sha-1',
    saveStatus: 'saved',
  });
}

describe('MarkdownReader media hydration & properties header', () => {
  beforeEach(() => {
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    cleanup();
    useDocumentStore.getState().reset();
    resetTransport();
  });

  it('hydrates markdown images into MediaRenderer using papyrion-asset:// URLs', async () => {
    seedActiveDocument({ tags: [], customFields: [] });
    render(
      <MarkdownReader
        markdown={'![diagram](../Assets/Images/pic.png)\n\n![[Assets/Images/other.png]]'}
        reading={READING}
      />,
    );

    await waitFor(() => {
      const img = document.querySelector<HTMLImageElement>('img[alt="diagram"]');
      expect(img).not.toBeNull();
      expect(img?.getAttribute('src')).toBe(
        'papyrion-asset://localhost/p1/Assets/Images/pic.png',
      );
    });

    await waitFor(() => {
      const imgs = document.querySelectorAll<HTMLImageElement>('img');
      const embedded = Array.from(imgs).find(
        (img) => img.getAttribute('src') === 'papyrion-asset://localhost/p1/Assets/Images/other.png',
      );
      expect(embedded).toBeDefined();
    });
  });

  it('renders an Obsidian-like properties header in Reading Mode and edits via minimal patches', async () => {
    const raw =
      '---\ntitle: Architecture\ncreated: 2026-12-18\nstatus: published\ntags:\n  - rust\n  - docs\n---\n\nBody content';
    const metadata: DocumentMetadata = {
      title: 'Architecture',
      created: '2026-12-18',
      status: 'published',
      tags: ['rust', 'docs'],
      customFields: [['author', 'Ada']],
    };
    seedActiveDocument(metadata, raw);

    const patchDocumentFrontmatter = vi.fn(async (rawContent: string, patch: FrontmatterPatch) => ({
      rawContent,
      bodyContent: 'Body content',
      metadata: {
        ...metadata,
        title: patch.set.find(([key]) => key === 'title')?.[1] as string | undefined,
      },
    }));
    setTransport(createMockTransport({ patchDocumentFrontmatter }));

    render(<MarkdownReader markdown="Body content" reading={READING} />);

    expect(await screen.findByTestId('document-properties-header')).toBeInTheDocument();
    expect(screen.getByLabelText('Document title')).toHaveValue('Architecture');
    expect(screen.getByLabelText('Created date')).toHaveValue('2026-12-18');
    expect(screen.getByLabelText('Document status')).toHaveValue('published');
    expect(screen.getByText('rust')).toBeInTheDocument();
    expect(screen.getByText('docs')).toBeInTheDocument();

    const titleInput = screen.getByLabelText('Document title');
    fireEvent.focus(titleInput);
    fireEvent.change(titleInput, { target: { value: 'Architecture Notes' } });
    fireEvent.blur(titleInput);

    await waitFor(() => expect(patchDocumentFrontmatter).toHaveBeenCalledTimes(1));
    const [, patch] = patchDocumentFrontmatter.mock.calls[0] as [string, FrontmatterPatch];
    expect(patch.set).toEqual([['title', 'Architecture Notes']]);
    expect(patch.remove).toEqual([]);
  });

  it('shows a YAML warning and disables header editing when frontmatter is malformed', async () => {
    seedActiveDocument({
      title: 'Untitled',
      tags: [],
      customFields: [],
      parseError: 'bad yaml',
    });
    render(<MarkdownReader markdown="Body" reading={READING} />);
    expect(await screen.findByRole('alert')).toHaveTextContent(/syntax error/i);
    expect(screen.getByLabelText('Document title')).toBeDisabled();
  });
});

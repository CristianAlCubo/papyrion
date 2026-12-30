import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { createRef } from 'react';
import { clearLivePreviewCache, parseMarkdownBlocks } from './livePreview';
import { CodeMirrorEditor } from './CodeMirrorEditor';
import type { CodeMirrorEditorHandle } from './CodeMirrorEditor';
import { useDocumentStore } from '../../stores/useDocumentStore';

vi.mock('@excalidraw/excalidraw', async () => {
  const React = await import('react');
  return {
    exportToSvg: vi.fn(async () => document.createElementNS('http://www.w3.org/2000/svg', 'svg')),
    Excalidraw: () => React.createElement('div', null, 'Excalidraw'),
    serializeAsJSON: vi.fn(() => '{}'),
  };
});

describe('parseMarkdownBlocks', () => {
  it('detects frontmatter, headings, code, math, tables, media, boards and prose', () => {
    const doc = [
      '---',
      'title: Live Preview',
      '---',
      '',
      '# Heading One',
      '',
      'Paragraph with **bold** text.',
      '',
      '```ts',
      'const x = 1;',
      '```',
      '',
      '$$',
      'E = mc^2',
      '$$',
      '',
      '| A | B |',
      '| --- | --- |',
      '| 1 | 2 |',
      '',
      '![diagram](../Assets/Images/pic.png)',
      '',
      '![[Boards/Flow.excalidraw]]',
      '',
      '- item one',
      '- item two',
      '',
      '> quoted line',
      '',
      '---',
    ].join('\n');

    const blocks = parseMarkdownBlocks(doc);
    const kinds = blocks.map((block) => block.kind);
    expect(kinds).toEqual([
      'frontmatter',
      'heading',
      'paragraph',
      'code',
      'math',
      'table',
      'media',
      'board',
      'list',
      'blockquote',
      'hr',
    ]);

    for (const block of blocks) {
      expect(doc.slice(block.from, block.to)).toBe(block.source);
    }
    const heading = blocks.find((block) => block.kind === 'heading');
    expect(heading?.source).toBe('# Heading One');
    const media = blocks.find((block) => block.kind === 'media');
    expect(media?.media?.src).toBe('../Assets/Images/pic.png');
    expect(media?.media?.rootRelative).toBe(false);
    const board = blocks.find((block) => block.kind === 'board');
    expect(board?.media?.isBoard).toBe(true);
    expect(board?.media?.boardPath).toBe('Boards/Flow.excalidraw');
  });

  it('treats unterminated frontmatter markers as normal content', () => {
    const blocks = parseMarkdownBlocks('---\n\n# Not frontmatter');
    expect(blocks.some((block) => block.kind === 'frontmatter')).toBe(false);
  });
});

describe('CodeMirror Live Preview rendering', () => {
  beforeEach(() => {
    clearLivePreviewCache();
    useDocumentStore.getState().reset();
  });

  afterEach(() => {
    cleanup();
    clearLivePreviewCache();
  });

  it('renders inactive blocks (headings, code) and reveals raw markdown for the active block', async () => {
    const doc = [
      '---',
      'title: Preview Demo',
      'created: 2026-12-18',
      'status: draft',
      'tags: []',
      '---',
      '',
      '# Rendered Heading',
      '',
      'Paragraph rendered when inactive.',
    ].join('\n');
    useDocumentStore.setState({
      metadata: {
        title: 'Preview Demo',
        created: '2026-12-18',
        status: 'draft',
        tags: [],
        customFields: [],
      },
      activeDocument: {
        projectId: 'p1',
        path: 'Notes/Preview.md',
        rawContent: doc,
        bodyContent: doc,
        metadata: {
          title: 'Preview Demo',
          created: '2026-12-18',
          status: 'draft',
          tags: [],
          customFields: [],
        },
        sha256: 'sha',
        modifiedAt: '2026-01-01T00:00:00Z',
        sizeBytes: doc.length,
      },
      projectId: 'p1',
      path: 'Notes/Preview.md',
    });

    const ref = createRef<CodeMirrorEditorHandle>();
    render(
      <CodeMirrorEditor
        ref={ref}
        value={doc}
        projectId="p1"
        docPath="Notes/Preview.md"
        initialSelection={{ anchor: doc.length, head: doc.length, scrollTop: 0 }}
      />,
    );

    // Inactive frontmatter is rendered as the properties header widget.
    await waitFor(() => {
      expect(screen.getByTestId('document-properties-header')).toBeInTheDocument();
    });
    expect(screen.getByLabelText('Document title')).toHaveValue('Preview Demo');

    // Cursor is at the end (inside the last paragraph), so the paragraph stays
    // as raw source while the inactive heading renders as a rich widget.
    await waitFor(() => {
      const heading = document.querySelector('.cm-livepreview-block[data-live-block="heading"]');
      expect(heading).not.toBeNull();
    });
    expect(
      document.querySelector('.cm-livepreview-block[data-live-block="paragraph"]'),
    ).toBeNull();
    const view = ref.current?.getView();
    expect(view).not.toBeNull();
    expect(view?.state.doc.lineAt(view.state.selection.main.from).text).toBe(
      'Paragraph rendered when inactive.',
    );

    // Clicking the heading widget enters raw Markdown source editing for that
    // block, and the now-inactive paragraph renders as a formatted widget.
    const headingWidget = document.querySelector<HTMLElement>(
      '.cm-livepreview-block[data-live-block="heading"]',
    );
    expect(headingWidget).not.toBeNull();
    await act(async () => {
      headingWidget?.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    });

    await waitFor(() => {
      const lineText = view?.state.doc.lineAt(view!.state.selection.main.from).text;
      expect(lineText).toBe('# Rendered Heading');
      expect(
        document.querySelector('.cm-livepreview-block[data-live-block="heading"]'),
      ).toBeNull();
      const paragraph = document.querySelector(
        '.cm-livepreview-block[data-live-block="paragraph"]',
      );
      expect(paragraph).not.toBeNull();
      expect(paragraph?.textContent).toContain('Paragraph rendered when inactive.');
    });

    // Moving the cursor back to the end renders the heading again.
    await act(async () => {
      view?.dispatch({ selection: { anchor: doc.length, head: doc.length } });
    });
    await waitFor(() => {
      expect(
        document.querySelector('.cm-livepreview-block[data-live-block="heading"]'),
      ).not.toBeNull();
      expect(
        document.querySelector('.cm-livepreview-block[data-live-block="paragraph"]'),
      ).toBeNull();
    });
  });
});

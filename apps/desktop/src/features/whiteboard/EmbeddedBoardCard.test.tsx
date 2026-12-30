import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { EmbeddedBoardCard } from './EmbeddedBoardCard';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';

vi.mock('@excalidraw/excalidraw', async () => {
  const React = await import('react');
  return {
    exportToSvg: vi.fn(async () => {
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      svg.setAttribute('data-testid', 'board-svg-preview');
      return svg;
    }),
    Excalidraw: () =>
      React.createElement('div', { 'data-testid': 'excalidraw-editor-stub' }, 'Excalidraw'),
    serializeAsJSON: vi.fn(() => '{}'),
  };
});

const BOARD_JSON = JSON.stringify({
  type: 'excalidraw',
  version: 2,
  source: 'https://papyrion.app',
  elements: [{ id: 'el-1' }, { id: 'el-2' }],
  appState: { gridSize: null, viewBackgroundColor: '#FAF7F0' },
  files: {},
});

describe('EmbeddedBoardCard', () => {
  beforeEach(() => {
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    useWorkspaceStore.getState().reset();
    resetTransport();
  });

  it('renders the preview card, element count and edit callback', async () => {
    const readBoard = vi.fn(async () => ({
      path: 'Boards/System.excalidraw',
      jsonContent: BOARD_JSON,
      sha256: 'sha-board',
    }));
    setTransport(createMockTransport({ readBoard }));
    const onEditRequested = vi.fn();

    render(
      <EmbeddedBoardCard
        projectId="p1"
        boardPath="Boards/System.excalidraw"
        onEditRequested={onEditRequested}
      />,
    );

    await waitFor(() => expect(screen.getByText('2 elements')).toBeInTheDocument());
    expect(screen.getByText('System.excalidraw')).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByTestId('board-svg-preview')).toBeInTheDocument(),
    );

    fireEvent.click(screen.getByRole('button', { name: /Edit Board/i }));
    expect(onEditRequested).toHaveBeenCalledWith('Boards/System.excalidraw');
    const overlay = await screen.findByRole('dialog', { name: 'Edit System.excalidraw' });
    expect(overlay).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId('excalidraw-editor-stub')).toBeInTheDocument());
  });

  it('handles missing boards with a Create Board action', async () => {
    const readBoard = vi.fn(async () => {
      throw { code: 'NOT_FOUND', message: 'board missing', retryable: false };
    });
    const createBoard = vi.fn(async (projectId: string, path: string) => ({
      path,
      content: BOARD_JSON,
      sha256: 'sha-new',
    }));
    setTransport(createMockTransport({ readBoard, createBoard }));

    render(<EmbeddedBoardCard projectId="p1" boardPath="Boards/Missing.excalidraw" />);

    const createButton = await screen.findByRole('button', {
      name: 'Board not found — Create Board',
    });
    fireEvent.click(createButton);
    await waitFor(() =>
      expect(createBoard).toHaveBeenCalledWith('p1', 'Boards/Missing.excalidraw'),
    );
  });
});

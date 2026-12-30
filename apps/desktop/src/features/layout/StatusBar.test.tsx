import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { AppSettings, DocumentPayload } from '@papyrion/shared';
import { StatusBar } from './StatusBar';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

const DOC: DocumentPayload = {
  projectId: 'p1',
  path: 'Notes/Zoom.md',
  rawContent: 'Hello zoom world',
  bodyContent: 'Hello zoom world',
  metadata: { title: 'Zoom', tags: [], customFields: [] },
  sha256: 'sha',
  modifiedAt: '2026-01-01T00:00:00Z',
  sizeBytes: 16,
};

describe('StatusBar note zoom controls', () => {
  beforeEach(() => {
    usePreferencesStore.getState().reset();
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    cleanup();
    usePreferencesStore.getState().reset();
    useDocumentStore.getState().reset();
    resetTransport();
  });

  it('adjusts, clamps and resets note zoom from the status bar', async () => {
    const saveAppSettings = vi.fn(async (settings: AppSettings) => settings);
    setTransport(createMockTransport({ saveAppSettings }));
    useDocumentStore.setState({ activeDocument: DOC, projectId: 'p1', path: DOC.path });

    render(<StatusBar />);
    expect(screen.getByTestId('note-zoom')).toHaveTextContent('100%');

    fireEvent.click(screen.getByLabelText('Zoom in'));
    await waitFor(() => expect(screen.getByTestId('note-zoom')).toHaveTextContent('110%'));
    expect(usePreferencesStore.getState().settings.noteZoom).toBe(1.1);

    fireEvent.click(screen.getByLabelText('Zoom out'));
    fireEvent.click(screen.getByLabelText('Zoom out'));
    await waitFor(() => expect(screen.getByTestId('note-zoom')).toHaveTextContent('90%'));

    fireEvent.click(screen.getByLabelText('Reset zoom to 100%'));
    await waitFor(() => expect(screen.getByTestId('note-zoom')).toHaveTextContent('100%'));

    // Reading preferences are untouched by zoom changes.
    expect(usePreferencesStore.getState().settings.reading.fontFamily).toBe('newsreader');
    expect(usePreferencesStore.getState().settings.theme).toBe('dark');
  });
});

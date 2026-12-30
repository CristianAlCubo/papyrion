import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { AppSettings } from '@papyrion/shared';
import { TopBar } from './TopBar';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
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

describe('TopBar language setting', () => {
  beforeEach(() => {
    usePreferencesStore.getState().reset();
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    resetTransport();
  });

  afterEach(() => {
    cleanup();
    usePreferencesStore.getState().reset();
    resetTransport();
  });

  it('shows the language selector top-right and switches UI strings to Spanish', async () => {
    const saveAppSettings = vi.fn(async (settings: AppSettings) => settings);
    setTransport(createMockTransport({ saveAppSettings }));

    render(
      <TopBar
        sidebarOpen={true}
        onToggleSidebar={() => undefined}
        inspectorOpen={false}
        onToggleInspector={() => undefined}
        onOpenReadingPreferences={() => undefined}
      />,
    );

    expect(screen.getByLabelText('Hide sidebar')).toBeInTheDocument();
    const select = screen.getByTestId('language-select');
    expect(select).toHaveValue('en');

    fireEvent.change(select, { target: { value: 'es' } });

    await waitFor(() => expect(screen.getByLabelText('Ocultar barra lateral')).toBeInTheDocument());
    expect(screen.getByLabelText('Preferencias de lectura')).toBeInTheDocument();
    expect(usePreferencesStore.getState().settings.language).toBe('es');
    expect(saveAppSettings).toHaveBeenCalled();
    const saved = saveAppSettings.mock.calls.at(-1)?.[0];
    expect(saved?.language).toBe('es');
    expect(saved?.theme).toBe('dark');
  });
});

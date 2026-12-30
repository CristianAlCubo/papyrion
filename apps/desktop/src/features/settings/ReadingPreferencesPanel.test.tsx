import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { AppSettings } from '@papyrion/shared';
import { ReadingPreferencesPanel } from './ReadingPreferencesPanel';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';

describe('ReadingPreferencesPanel', () => {
  beforeEach(() => {
    usePreferencesStore.getState().reset();
    resetTransport();
    document.documentElement.dataset.theme = 'dark';
  });

  it('updates reading CSS custom properties without mutating global data-theme', async () => {
    const saveAppSettings = vi.fn(async (settings: AppSettings) => settings);
    setTransport(createMockTransport({ saveAppSettings }));

    render(<ReadingPreferencesPanel open onClose={() => undefined} />);
    const scope = document.querySelector('.papyrion-reader-scope') as HTMLElement | null;
    expect(scope).not.toBeNull();
    if (!scope) return;

    expect(scope.style.getPropertyValue('--reader-font-size')).toBe('17px');
    expect(scope.style.getPropertyValue('--reader-content-width')).toBe('740px');
    expect(scope.getAttribute('data-code-theme')).toBe('match-ui');

    fireEvent.change(screen.getByLabelText('Document Font'), {
      target: { value: 'ibm-plex-sans' },
    });
    expect(scope.style.getPropertyValue('--reader-font-family')).toContain('IBM Plex Sans');

    fireEvent.change(screen.getByLabelText('Code Block Theme'), {
      target: { value: 'editorial-dark' },
    });
    expect(scope.getAttribute('data-code-theme')).toBe('editorial-dark');

    fireEvent.change(screen.getByLabelText('Font Size'), {
      target: { value: '20' },
    });
    expect(scope.style.getPropertyValue('--reader-font-size')).toBe('20px');

    fireEvent.change(screen.getByLabelText('Content Width'), {
      target: { value: '900' },
    });
    expect(scope.style.getPropertyValue('--reader-content-width')).toBe('900px');

    fireEvent.change(screen.getByLabelText('Line Height'), {
      target: { value: '1.9' },
    });
    expect(scope.style.getPropertyValue('--reader-line-height')).toBe('1.9');

    fireEvent.change(screen.getByLabelText('Paragraph Spacing'), {
      target: { value: '1.5' },
    });
    expect(scope.style.getPropertyValue('--reader-paragraph-spacing')).toBe('1.5em');

    fireEvent.change(screen.getByLabelText('Code Font Size'), {
      target: { value: '16' },
    });
    expect(scope.style.getPropertyValue('--reader-code-font-size')).toBe('16px');

    // Global UI theme stays untouched by reading preference changes.
    expect(document.documentElement.dataset.theme).toBe('dark');

    await waitFor(() => expect(saveAppSettings).toHaveBeenCalled());
    const state = usePreferencesStore.getState();
    expect(state.settings.theme).toBe('dark');
    expect(state.settings.reading).toMatchObject({
      fontFamily: 'ibm-plex-sans',
      fontSizePx: 20,
      contentWidthPx: 900,
      lineHeight: 1.9,
      paragraphSpacingEm: 1.5,
      codeTheme: 'editorial-dark',
      codeFontSizePx: 16,
    });
    const lastCall = saveAppSettings.mock.calls.at(-1);
    expect(lastCall?.[0].theme).toBe('dark');
    expect(lastCall?.[0].reading.codeTheme).toBe('editorial-dark');
  });
});

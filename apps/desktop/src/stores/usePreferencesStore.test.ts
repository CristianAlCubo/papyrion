import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppSettings } from '@papyrion/shared';
import { DEFAULT_SETTINGS, usePreferencesStore } from './usePreferencesStore';
import { resetTransport, setTransport } from '../lib/transport';
import { createMockTransport } from '../test/mockTransport';

function settingsWith(overrides: Partial<AppSettings>): AppSettings {
  return {
    ...DEFAULT_SETTINGS,
    reading: { ...DEFAULT_SETTINGS.reading },
    ...overrides,
  };
}

describe('usePreferencesStore', () => {
  beforeEach(() => {
    usePreferencesStore.getState().reset();
    resetTransport();
    document.documentElement.dataset.theme = 'dark';
  });

  it('toggles Dark/Light theme and updates <html data-theme> without touching reading prefs', async () => {
    const getAppSettings = vi.fn(async () => settingsWith({ theme: 'dark' as const }));
    const saveAppSettings = vi.fn(async (settings: AppSettings) => settings);
    setTransport(createMockTransport({ getAppSettings, saveAppSettings }));

    await usePreferencesStore.getState().loadSettings();
    expect(document.documentElement.dataset.theme).toBe('dark');

    const ok = await usePreferencesStore.getState().toggleTheme();
    expect(ok).toBe(true);
    expect(usePreferencesStore.getState().settings.theme).toBe('light');
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(usePreferencesStore.getState().settings.reading).toEqual(DEFAULT_SETTINGS.reading);
    expect(saveAppSettings).toHaveBeenCalledTimes(1);

    await usePreferencesStore.getState().toggleTheme();
    expect(usePreferencesStore.getState().settings.theme).toBe('dark');
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(usePreferencesStore.getState().settings.reading).toEqual(DEFAULT_SETTINGS.reading);
  });

  it('applies loaded settings to the document theme', async () => {
    const loaded = settingsWith({
      theme: 'light',
      reading: { ...DEFAULT_SETTINGS.reading, fontSizePx: 21, codeTheme: 'editorial-dark' },
    });
    setTransport(createMockTransport({ getAppSettings: vi.fn(async () => loaded) }));

    await usePreferencesStore.getState().loadSettings();
    const state = usePreferencesStore.getState();
    expect(state.loaded).toBe(true);
    expect(state.settings.theme).toBe('light');
    expect(state.settings.reading.fontSizePx).toBe(21);
    expect(state.settings.reading.codeTheme).toBe('editorial-dark');
    expect(document.documentElement.dataset.theme).toBe('light');
  });

  it('updates reading preferences without mutating data-theme', async () => {
    const saveAppSettings = vi.fn(async (settings: AppSettings) => settings);
    setTransport(createMockTransport({ saveAppSettings }));
    document.documentElement.dataset.theme = 'dark';

    await usePreferencesStore.getState().updateReading({
      fontFamily: 'ibm-plex-mono',
      fontSizePx: 20,
      codeTheme: 'editorial-light',
    });
    const state = usePreferencesStore.getState();
    expect(state.settings.reading.fontFamily).toBe('ibm-plex-mono');
    expect(state.settings.reading.fontSizePx).toBe(20);
    expect(state.settings.reading.codeTheme).toBe('editorial-light');
    expect(state.settings.theme).toBe('dark');
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(saveAppSettings).toHaveBeenCalled();
  });

  it('persists language and note zoom without mutating reading prefs or theme', async () => {
    const saveAppSettings = vi.fn(async (settings: AppSettings) => settings);
    setTransport(createMockTransport({ saveAppSettings }));

    await usePreferencesStore.getState().setLanguage('es');
    expect(usePreferencesStore.getState().settings.language).toBe('es');

    await usePreferencesStore.getState().setNoteZoom(1.5);
    expect(usePreferencesStore.getState().settings.noteZoom).toBe(1.5);
    await usePreferencesStore.getState().zoomIn();
    expect(usePreferencesStore.getState().settings.noteZoom).toBe(1.6);
    await usePreferencesStore.getState().setNoteZoom(9);
    expect(usePreferencesStore.getState().settings.noteZoom).toBe(2);
    await usePreferencesStore.getState().setNoteZoom(0.01);
    expect(usePreferencesStore.getState().settings.noteZoom).toBe(0.5);
    await usePreferencesStore.getState().resetZoom();
    expect(usePreferencesStore.getState().settings.noteZoom).toBe(1);

    const state = usePreferencesStore.getState().settings;
    expect(state.theme).toBe('dark');
    expect(state.reading).toEqual(DEFAULT_SETTINGS.reading);
  });

  it('records errors gracefully when saving settings fails', async () => {
    const saveAppSettings = vi.fn(async () => {
      throw new Error('settings file read-only');
    });
    setTransport(createMockTransport({ saveAppSettings }));
    const ok = await usePreferencesStore.getState().setTheme('light');
    expect(ok).toBe(false);
    expect(usePreferencesStore.getState().error).toBe('settings file read-only');
  });
});

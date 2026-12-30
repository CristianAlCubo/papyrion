import { create } from 'zustand';
import type { AppSettings, Language, ReadingPreferences, ThemeMode } from '@papyrion/shared';
import { errorMessage, getTransport } from '../lib/transport';
import { applyUiZoom, clampUiZoom, UI_ZOOM_STEP } from '../lib/uiZoom';

export const DEFAULT_SETTINGS: AppSettings = {
  language: 'en',
  theme: 'dark',
  uiZoom: 1,
  reading: {
    fontFamily: 'newsreader',
    fontSizePx: 17,
    contentWidthPx: 740,
    lineHeight: 1.7,
    paragraphSpacingEm: 1.15,
    codeTheme: 'match-ui',
    codeFontSizePx: 14,
  },
  autosaveDebounceMs: 1000,
  sidebarWidthPx: 250,
  inspectorWidthPx: 290,
};

export function applyThemeToDocument(theme: ThemeMode): void {
  if (typeof document === 'undefined') return;
  document.documentElement.dataset.theme = theme;
}

export interface PreferencesState {
  settings: AppSettings;
  loaded: boolean;
  saving: boolean;
  error: string | null;
  loadSettings: () => Promise<void>;
  saveSettings: (settings: AppSettings) => Promise<boolean>;
  setTheme: (theme: ThemeMode) => Promise<boolean>;
  toggleTheme: () => Promise<boolean>;
  setLanguage: (language: Language) => Promise<boolean>;
  setUiZoom: (zoom: number) => Promise<boolean>;
  zoomIn: () => Promise<boolean>;
  zoomOut: () => Promise<boolean>;
  resetZoom: () => Promise<boolean>;
  updateReading: (patch: Partial<ReadingPreferences>) => Promise<boolean>;
  setLastActiveProjectId: (projectId: string | undefined) => Promise<boolean>;
  reset: () => void;
}

function cloneDefaultSettings(): AppSettings {
  return { ...DEFAULT_SETTINGS, reading: { ...DEFAULT_SETTINGS.reading } };
}

export const usePreferencesStore = create<PreferencesState>((set, get) => ({
  settings: cloneDefaultSettings(),
  loaded: false,
  saving: false,
  error: null,

  loadSettings: async () => {
    try {
      const raw = await getTransport().getAppSettings();
      const settings: AppSettings = {
        ...DEFAULT_SETTINGS,
        ...raw,
        language: raw.language === 'es' ? 'es' : 'en',
        uiZoom: clampUiZoom(raw.uiZoom ?? DEFAULT_SETTINGS.uiZoom),
        reading: { ...DEFAULT_SETTINGS.reading, ...raw.reading },
      };
      applyThemeToDocument(settings.theme);
      applyUiZoom(settings.uiZoom);
      set({ settings, loaded: true, error: null });
    } catch (error) {
      applyThemeToDocument(get().settings.theme);
      set({ loaded: true, error: errorMessage(error) });
    }
  },

  saveSettings: async (settings) => {
    set({ settings, saving: true, error: null });
    if (settings.theme) applyThemeToDocument(settings.theme);
    try {
      const saved = await getTransport().saveAppSettings(settings);
      set({ settings: saved ?? settings, saving: false });
      return true;
    } catch (error) {
      set({ saving: false, error: errorMessage(error) });
      return false;
    }
  },

  setTheme: async (theme) => {
    // Theme changes only touch settings.theme; reading preferences are untouched.
    applyThemeToDocument(theme);
    return get().saveSettings({ ...get().settings, theme });
  },

  toggleTheme: async () => {
    const nextTheme: ThemeMode = get().settings.theme === 'dark' ? 'light' : 'dark';
    return get().setTheme(nextTheme);
  },

  setLanguage: async (language) => {
    // Language changes only touch settings.language; theme and reading prefs are untouched.
    return get().saveSettings({ ...get().settings, language });
  },

  setUiZoom: async (zoom) => {
    const uiZoom = clampUiZoom(zoom);
    if (uiZoom === get().settings.uiZoom) return true;
    // Interface zoom never touches reading preferences or theme.
    applyUiZoom(uiZoom);
    set({ settings: { ...get().settings, uiZoom } });
    return get().saveSettings({ ...get().settings, uiZoom });
  },

  zoomIn: async () => get().setUiZoom(get().settings.uiZoom + UI_ZOOM_STEP),

  zoomOut: async () => get().setUiZoom(get().settings.uiZoom - UI_ZOOM_STEP),

  resetZoom: async () => get().setUiZoom(1),

  updateReading: async (patch) => {
    // Reading preference changes never mutate data-theme on <html>.
    const next: AppSettings = {
      ...get().settings,
      reading: { ...get().settings.reading, ...patch },
    };
    return get().saveSettings(next);
  },

  setLastActiveProjectId: async (projectId) => {
    const next: AppSettings = { ...get().settings, lastActiveProjectId: projectId };
    set({ settings: next });
    try {
      const saved = await getTransport().saveAppSettings(next);
      set({ settings: saved ?? next });
      return true;
    } catch (error) {
      set({ error: errorMessage(error) });
      return false;
    }
  },

  reset: () => {
    set({
      settings: cloneDefaultSettings(),
      loaded: false,
      saving: false,
      error: null,
    });
  },
}));

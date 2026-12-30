import type { CSSProperties } from 'react';
import type { ReadingFontFamily, ReadingPreferences } from '@papyrion/shared';

export type ReadingCssVarMap = {
  '--reader-font-family': string;
  '--reader-font-size': string;
  '--reader-content-width': string;
  '--reader-line-height': string;
  '--reader-paragraph-spacing': string;
  '--reader-code-font-size': string;
};

export const NOTE_ZOOM_MIN = 0.5;
export const NOTE_ZOOM_MAX = 2.0;
export const NOTE_ZOOM_STEP = 0.1;

export function clampNoteZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  const clamped = Math.min(NOTE_ZOOM_MAX, Math.max(NOTE_ZOOM_MIN, value));
  return Math.round(clamped * 100) / 100;
}

export function readingFontVar(family: ReadingFontFamily): string {
  switch (family) {
    case 'newsreader':
      return "'Newsreader', 'Source Serif 4', Georgia, serif";
    case 'literata':
      return "'Literata', 'Source Serif 4', Georgia, serif";
    case 'source-serif-4':
      return "'Source Serif 4', Georgia, 'Times New Roman', serif";
    case 'instrument-sans':
      return "'Instrument Sans', 'IBM Plex Sans', system-ui, sans-serif";
    case 'ibm-plex-sans':
      return "'IBM Plex Sans', system-ui, -apple-system, 'Segoe UI', sans-serif";
    case 'jetbrains-mono':
      return "'JetBrains Mono', 'IBM Plex Mono', ui-monospace, monospace";
    case 'ibm-plex-mono':
      return "'IBM Plex Mono', ui-monospace, 'SFMono-Regular', Menlo, monospace";
  }
}

export function readingPreferencesToCssVars(
  reading: ReadingPreferences,
  zoom = 1,
): ReadingCssVarMap {
  const scale = clampNoteZoom(zoom);
  return {
    '--reader-font-family': readingFontVar(reading.fontFamily),
    '--reader-font-size': `${Math.round(reading.fontSizePx * scale * 100) / 100}px`,
    '--reader-content-width': `${Math.round(reading.contentWidthPx * scale)}px`,
    '--reader-line-height': String(reading.lineHeight),
    '--reader-paragraph-spacing': `${reading.paragraphSpacingEm}em`,
    '--reader-code-font-size': `${Math.round(reading.codeFontSizePx * scale * 100) / 100}px`,
  };
}

export function readingPreferencesToStyle(
  reading: ReadingPreferences,
  zoom = 1,
): CSSProperties {
  return readingPreferencesToCssVars(reading, zoom) as unknown as CSSProperties;
}

export function applyReadingPreferencesToElement(
  element: HTMLElement,
  reading: ReadingPreferences,
  zoom = 1,
): void {
  const vars = readingPreferencesToCssVars(reading, zoom);
  for (const [key, value] of Object.entries(vars)) {
    element.style.setProperty(key, value);
  }
  element.dataset.codeTheme = reading.codeTheme;
}

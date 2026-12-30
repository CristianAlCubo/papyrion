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

export function readingPreferencesToCssVars(reading: ReadingPreferences): ReadingCssVarMap {
  return {
    '--reader-font-family': readingFontVar(reading.fontFamily),
    '--reader-font-size': `${reading.fontSizePx}px`,
    '--reader-content-width': `${reading.contentWidthPx}px`,
    '--reader-line-height': String(reading.lineHeight),
    '--reader-paragraph-spacing': `${reading.paragraphSpacingEm}em`,
    '--reader-code-font-size': `${reading.codeFontSizePx}px`,
  };
}

export function readingPreferencesToStyle(reading: ReadingPreferences): CSSProperties {
  return readingPreferencesToCssVars(reading) as unknown as CSSProperties;
}

export function applyReadingPreferencesToElement(
  element: HTMLElement,
  reading: ReadingPreferences,
): void {
  const vars = readingPreferencesToCssVars(reading);
  for (const [key, value] of Object.entries(vars)) {
    element.style.setProperty(key, value);
  }
  element.dataset.codeTheme = reading.codeTheme;
}

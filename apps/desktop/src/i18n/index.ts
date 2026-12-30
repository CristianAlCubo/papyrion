import type { Language } from '@papyrion/shared';
import { en } from './en';
import type { TranslationKey } from './en';
import { es } from './es';

export type { TranslationKey };
export type { Language };

export const LANGUAGES: Array<{ code: Language; labelKey: TranslationKey }> = [
  { code: 'en', labelKey: 'topbar.languageEn' },
  { code: 'es', labelKey: 'topbar.languageEs' },
];

export const DEFAULT_LANGUAGE: Language = 'en';

const catalogs: Record<Language, Partial<Record<string, string>>> = {
  en,
  es,
};

function interpolate(template: string, vars?: Record<string, string | number>): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) => {
    const value = vars[name];
    return value === undefined ? match : String(value);
  });
}

/**
 * Resolves a translation from the requested language with automatic English
 * fallback for missing keys, and finally returns the key itself if unknown.
 */
export function translateWithFallback(
  primary: Partial<Record<string, string>> | undefined,
  fallback: Partial<Record<string, string>>,
  key: string,
  vars?: Record<string, string | number>,
): string {
  const fromPrimary = primary?.[key];
  const template =
    typeof fromPrimary === 'string' && fromPrimary.length > 0
      ? fromPrimary
      : fallback[key] ?? key;
  return interpolate(template, vars);
}

export function translate(
  language: Language,
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  const catalog = catalogs[language] ?? catalogs.en;
  return translateWithFallback(catalog, en, key, vars);
}

export function getCatalog(language: Language): Partial<Record<string, string>> {
  return catalogs[language] ?? catalogs.en;
}

export function resolveLanguage(raw: string | null | undefined): Language {
  return raw === 'es' ? 'es' : 'en';
}

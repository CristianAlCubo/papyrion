import { useCallback } from 'react';
import type { Language } from '@papyrion/shared';
import { usePreferencesStore } from '../stores/usePreferencesStore';
import { resolveLanguage, translate } from './index';
import type { TranslationKey } from './index';

export type Translator = (
  key: TranslationKey,
  vars?: Record<string, string | number>,
) => string;

export function useI18n(): { t: Translator; language: Language } {
  const language = usePreferencesStore((s) => resolveLanguage(s.settings.language));
  const t = useCallback<Translator>(
    (key, vars) => translate(language, key, vars),
    [language],
  );
  return { t, language };
}

/** Non-hook translator for imperative stores/helpers (e.g. toasts). */
export function tGlobal(
  key: TranslationKey,
  vars?: Record<string, string | number>,
): string {
  const language = resolveLanguage(usePreferencesStore.getState().settings.language);
  return translate(language, key, vars);
}

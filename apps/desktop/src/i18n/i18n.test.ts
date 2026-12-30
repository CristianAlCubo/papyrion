import { describe, expect, it } from 'vitest';
import { getCatalog, resolveLanguage, translate, translateWithFallback } from './index';
import { en } from './en';

describe('i18n system', () => {
  it('translates keys in English and Spanish', () => {
    expect(translate('en', 'topbar.export')).toBe('Export');
    expect(translate('es', 'topbar.export')).toBe('Exportar');
    expect(translate('es', 'mode.edit')).toBe('Editar');
    expect(translate('en', 'status.wordsChars', { words: 12, chars: 80 })).toBe(
      '12 words · 80 chars',
    );
    expect(translate('es', 'status.wordsChars', { words: 12, chars: 80 })).toBe(
      '12 palabras · 80 caracteres',
    );
  });

  it('falls back to English when a key has no translation yet', () => {
    // Simulate a future key that exists only in the English catalog.
    const partialSpanish = { 'topbar.export': 'Exportar' };
    expect(
      translateWithFallback(partialSpanish, getCatalog('en'), 'topbar.export'),
    ).toBe('Exportar');
    expect(
      translateWithFallback(partialSpanish, getCatalog('en'), 'topbar.searchNotes'),
    ).toBe('Search notes');
    // Completely unknown keys degrade to the key itself, never crash.
    expect(translateWithFallback({}, en, 'some.future.key')).toBe('some.future.key');
  });

  it('resolves unsupported or missing languages to English', () => {
    expect(resolveLanguage('es')).toBe('es');
    expect(resolveLanguage('en')).toBe('en');
    expect(resolveLanguage('fr')).toBe('en');
    expect(resolveLanguage(undefined)).toBe('en');
  });

  it('ships Spanish translations for core navigation and settings strings', () => {
    const spanish = getCatalog('es');
    expect(spanish['sidebar.explorer']).toBe('Explorador');
    expect(spanish['readingPrefs.title']).toBe('Preferencias de lectura');
    expect(spanish['docHeader.more']).toBe('Más propiedades');
  });
});

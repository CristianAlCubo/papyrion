import { Button, Modal, Select } from '@papyrion/ui';
import type { CodeBlockTheme, ReadingFontFamily, ReadingPreferences } from '@papyrion/shared';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { readingPreferencesToStyle } from '../../lib/readingPreferences';
import { useI18n } from '../../i18n/useI18n';

export interface ReadingPreferencesPanelProps {
  open: boolean;
  onClose: () => void;
}

interface SliderFieldProps {
  id: string;
  label: string;
  min: number;
  max: number;
  step: number;
  value: number;
  display: string;
  onChange: (value: number) => void;
}

function SliderField({ id, label, min, max, step, value, display, onChange }: SliderFieldProps) {
  return (
    <div className="pyr-field">
      <label className="pyr-field__label" htmlFor={id}>
        <span>{label}</span>
        <span className="pyr-field__value">{display}</span>
      </label>
      <input
        id={id}
        className="pyr-range"
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={label}
        onChange={(event) => onChange(Number(event.target.value))}
      />
    </div>
  );
}

export function ReadingPreferencesPanel({ open, onClose }: ReadingPreferencesPanelProps) {
  const { t } = useI18n();
  const reading = usePreferencesStore((s) => s.settings.reading);
  const noteZoom = usePreferencesStore((s) => s.settings.noteZoom ?? 1);
  const updateReading = usePreferencesStore((s) => s.updateReading);

  const patch = (changes: Partial<ReadingPreferences>) => {
    void updateReading(changes);
  };

  const previewStyle = readingPreferencesToStyle(reading, noteZoom);

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={t('readingPrefs.title')}
      size="lg"
      footer={
        <Button variant="secondary" onClick={onClose}>
          {t('readingPrefs.done')}
        </Button>
      }
    >
      <div className="papyrion-reading-prefs">
        <div className="papyrion-reading-prefs__controls">
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="reading-font-family">
              {t('readingPrefs.docFont')}
            </label>
            <Select
              id="reading-font-family"
              value={reading.fontFamily}
              onChange={(event) => patch({ fontFamily: event.target.value as ReadingFontFamily })}
            >
              <optgroup label="Serif">
                <option value="newsreader">Newsreader</option>
                <option value="literata">Literata</option>
                <option value="source-serif-4">Source Serif 4</option>
              </optgroup>
              <optgroup label="Sans">
                <option value="instrument-sans">Instrument Sans</option>
                <option value="ibm-plex-sans">IBM Plex Sans</option>
              </optgroup>
              <optgroup label="Mono">
                <option value="jetbrains-mono">JetBrains Mono</option>
                <option value="ibm-plex-mono">IBM Plex Mono</option>
              </optgroup>
            </Select>
          </div>

          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="reading-code-theme">
              {t('readingPrefs.codeTheme')}
            </label>
            <Select
              id="reading-code-theme"
              value={reading.codeTheme}
              onChange={(event) => patch({ codeTheme: event.target.value as CodeBlockTheme })}
            >
              <option value="editorial-dark">{t('readingPrefs.editorialDark')}</option>
              <option value="editorial-light">{t('readingPrefs.editorialLight')}</option>
              <option value="match-ui">{t('readingPrefs.matchUi')}</option>
            </Select>
          </div>

          <SliderField
            id="reading-font-size"
            label={t('readingPrefs.fontSize')}
            min={14}
            max={24}
            step={1}
            value={reading.fontSizePx}
            display={`${reading.fontSizePx}px`}
            onChange={(value) => patch({ fontSizePx: value })}
          />
          <SliderField
            id="reading-content-width"
            label={t('readingPrefs.contentWidth')}
            min={560}
            max={1100}
            step={10}
            value={reading.contentWidthPx}
            display={`${reading.contentWidthPx}px`}
            onChange={(value) => patch({ contentWidthPx: value })}
          />
          <SliderField
            id="reading-line-height"
            label={t('readingPrefs.lineHeight')}
            min={1.3}
            max={2.1}
            step={0.05}
            value={reading.lineHeight}
            display={reading.lineHeight.toFixed(2)}
            onChange={(value) => patch({ lineHeight: value })}
          />
          <SliderField
            id="reading-paragraph-spacing"
            label={t('readingPrefs.paragraphSpacing')}
            min={0.6}
            max={2}
            step={0.05}
            value={reading.paragraphSpacingEm}
            display={`${reading.paragraphSpacingEm.toFixed(2)}em`}
            onChange={(value) => patch({ paragraphSpacingEm: value })}
          />
          <SliderField
            id="reading-code-font-size"
            label={t('readingPrefs.codeFontSize')}
            min={12}
            max={18}
            step={1}
            value={reading.codeFontSizePx}
            display={`${reading.codeFontSizePx}px`}
            onChange={(value) => patch({ codeFontSizePx: value })}
          />
        </div>

        <div className="papyrion-reading-prefs__preview">
          <span className="pyr-field__label">{t('readingPrefs.livePreview')}</span>
          <div
            className="papyrion-reader-scope papyrion-reader-preview"
            data-code-theme={reading.codeTheme}
            style={previewStyle}
          >
            <div className="papyrion-reader-content">
              <h2>{t('readingPrefs.previewHeading')}</h2>
              <p>{t('readingPrefs.previewText')}</p>
              <blockquote>{t('readingPrefs.previewQuote')}</blockquote>
              <pre>
                <code>{'const pages = 1_240;\nrender(pages);'}</code>
              </pre>
              <p>
                <span className="papyrion-wikilink">{t('readingPrefs.previewLink')}</span> · <em>emphasis</em> ·{' '}
                <code>inline_code()</code>
              </p>
            </div>
          </div>
        </div>
      </div>
    </Modal>
  );
}

import { ChevronRight, Download, Languages, Moon, PanelLeft, PanelRight, Search, Sun, Type } from 'lucide-react';
import type { Language } from '@papyrion/shared';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useI18n } from '../../i18n/useI18n';
import { LANGUAGES } from '../../i18n';
import { AutosaveStatusBadge } from '../editor/AutosaveStatusBadge';
import { ViewModeToggle } from '../reader/DocumentWorkspace';

export interface TopBarProps {
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  inspectorOpen: boolean;
  onToggleInspector: () => void;
  onOpenReadingPreferences: () => void;
  onOpenSearch?: () => void;
  onOpenExport?: () => void;
}

export function TopBar({
  sidebarOpen,
  onToggleSidebar,
  inspectorOpen,
  onToggleInspector,
  onOpenReadingPreferences,
  onOpenSearch,
  onOpenExport,
}: TopBarProps) {
  const { t, language } = useI18n();
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const selectedPath = useWorkspaceStore((s) => s.selectedPath);
  const theme = usePreferencesStore((s) => s.settings.theme);
  const toggleTheme = usePreferencesStore((s) => s.toggleTheme);
  const setLanguage = usePreferencesStore((s) => s.setLanguage);

  const segments = selectedPath ? selectedPath.split('/') : [];

  return (
    <header className="papyrion-topbar">
      <button
        type="button"
        className="papyrion-icon-btn"
        aria-label={sidebarOpen ? t('topbar.hideSidebar') : t('topbar.showSidebar')}
        aria-pressed={sidebarOpen}
        title={sidebarOpen ? t('topbar.hideSidebar') : t('topbar.showSidebar')}
        onClick={onToggleSidebar}
      >
        <PanelLeft size={16} strokeWidth={1.6} />
      </button>

      <nav className="papyrion-breadcrumb" aria-label={t('topbar.breadcrumb')}>
        <span className="papyrion-breadcrumb__root">Papyrion</span>
        {activeProject ? (
          <>
            <ChevronRight size={13} strokeWidth={1.6} className="papyrion-breadcrumb__sep" />
            <span className="papyrion-breadcrumb__project">{activeProject.name}</span>
          </>
        ) : null}
        {segments.map((segment, index) => (
          <span className="papyrion-breadcrumb__part" key={`${segment}-${index}`}>
            <ChevronRight size={13} strokeWidth={1.6} className="papyrion-breadcrumb__sep" />
            <span
              className={
                index === segments.length - 1 ? 'papyrion-breadcrumb__current' : undefined
              }
            >
              {segment}
            </span>
          </span>
        ))}
      </nav>

      <div className="papyrion-topbar__right">
        <AutosaveStatusBadge />
        <ViewModeToggle />

        {onOpenSearch ? (
          <button
            type="button"
            className="papyrion-icon-btn"
            aria-label={t('topbar.searchNotes')}
            title={t('topbar.searchNotesTitle')}
            onClick={onOpenSearch}
          >
            <Search size={16} strokeWidth={1.6} />
          </button>
        ) : null}
        {onOpenExport ? (
          <button
            type="button"
            className="papyrion-icon-btn"
            aria-label={t('topbar.export')}
            title={t('topbar.exportTitle')}
            data-testid="export-trigger"
            onClick={onOpenExport}
          >
            <Download size={16} strokeWidth={1.6} />
          </button>
        ) : null}
        <button
          type="button"
          className="papyrion-icon-btn"
          aria-label={t('topbar.readingPreferences')}
          title={t('topbar.readingPreferencesTitle')}
          onClick={onOpenReadingPreferences}
        >
          <Type size={16} strokeWidth={1.6} />
        </button>
        <button
          type="button"
          className="papyrion-icon-btn"
          aria-label={t('topbar.toggleInspector')}
          aria-pressed={inspectorOpen}
          title={t('topbar.toggleInspectorTitle')}
          onClick={onToggleInspector}
        >
          <PanelRight size={16} strokeWidth={1.6} />
        </button>
        <label className="papyrion-lang-select" title={t('topbar.language')}>
          <Languages size={14} strokeWidth={1.6} aria-hidden="true" />
          <select
            aria-label={t('topbar.language')}
            data-testid="language-select"
            value={language}
            onChange={(event) => {
              void setLanguage(event.target.value as Language);
            }}
          >
            {LANGUAGES.map((item) => (
              <option key={item.code} value={item.code}>
                {t(item.labelKey)}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="papyrion-icon-btn"
          aria-label={theme === 'dark' ? t('topbar.switchLight') : t('topbar.switchDark')}
          title={theme === 'dark' ? t('topbar.switchLight') : t('topbar.switchDark')}
          onClick={() => {
            void toggleTheme();
          }}
        >
          {theme === 'dark' ? (
            <Sun size={16} strokeWidth={1.6} />
          ) : (
            <Moon size={16} strokeWidth={1.6} />
          )}
        </button>
      </div>
    </header>
  );
}

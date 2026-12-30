import { History, Link2, SlidersHorizontal } from 'lucide-react';
import { Tabs } from '@papyrion/ui';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useUiStore } from '../../stores/useUiStore';
import type { InspectorTab } from '../../stores/useUiStore';
import { PropertiesPanel } from '../properties/PropertiesPanel';
import { ReferencesPanel } from '../references/ReferencesPanel';
import { VersionHistoryDrawer } from '../versions/VersionHistoryDrawer';
import { useI18n } from '../../i18n/useI18n';

export function InspectorDrawer() {
  const { t } = useI18n();
  const inspectorOpen = useUiStore((s) => s.inspectorOpen);
  const inspectorTab = useUiStore((s) => s.inspectorTab);
  const setInspectorTab = useUiStore((s) => s.setInspectorTab);
  const inspectorWidthPx = usePreferencesStore((s) => s.settings.inspectorWidthPx);

  const tabItems = [
    {
      id: 'properties',
      label: t('inspector.properties'),
      icon: <SlidersHorizontal size={13} strokeWidth={1.6} />,
    },
    {
      id: 'references',
      label: t('inspector.references'),
      icon: <Link2 size={13} strokeWidth={1.6} />,
    },
    {
      id: 'history',
      label: t('inspector.history'),
      icon: <History size={13} strokeWidth={1.6} />,
    },
  ];

  if (!inspectorOpen) return null;

  return (
    <aside
      className="papyrion-inspector"
      style={{ width: `${inspectorWidthPx}px` }}
      aria-label={t('inspector.aria')}
    >
      <div className="papyrion-inspector__tabs">
        <Tabs
          items={tabItems}
          value={inspectorTab}
          onChange={(id) => setInspectorTab(id as InspectorTab)}
          ariaLabel={t('inspector.sections')}
        />
      </div>
      <div className="papyrion-inspector__body">
        {inspectorTab === 'properties' ? <PropertiesPanel /> : null}
        {inspectorTab === 'references' ? <ReferencesPanel /> : null}
        {inspectorTab === 'history' ? <VersionHistoryDrawer /> : null}
      </div>
    </aside>
  );
}

import { useEffect, useState } from 'react';
import { Toast } from '@papyrion/ui';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useUiStore } from '../../stores/useUiStore';
import { useRecoveryStore } from '../../stores/useRecoveryStore';
import { useExplorerFilterStore } from '../../stores/useExplorerFilterStore';
import { useToastStore } from '../../stores/useToastStore';
import { useSearchStore } from '../../stores/useSearchStore';
import { useSyncStore } from '../../stores/useSyncStore';
import { isTauriRuntime } from '../../lib/transport';
import { ShortcutRegistry } from '../../lib/shortcuts';
import { Sidebar } from './Sidebar';
import { TopBar } from './TopBar';
import { StatusBar } from './StatusBar';
import { InspectorDrawer } from './InspectorDrawer';
import { DocumentWorkspace } from '../reader/DocumentWorkspace';
import { ReadingPreferencesPanel } from '../settings/ReadingPreferencesPanel';
import { RecoveryModal } from '../recovery/RecoveryModal';
import { QuickSearchModal } from '../search/QuickSearchModal';
import { ExportModal } from '../export/ExportModal';
import { ConflictResolutionModal } from '../sync/ConflictResolutionModal';

export function AppShell() {
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [preferencesOpen, setPreferencesOpen] = useState(false);

  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const selectedPath = useWorkspaceStore((s) => s.selectedPath);
  const error = useWorkspaceStore((s) => s.error);
  const clearError = useWorkspaceStore((s) => s.clearError);

  const inspectorOpen = useUiStore((s) => s.inspectorOpen);
  const toggleInspector = useUiStore((s) => s.toggleInspector);
  const toast = useToastStore((s) => s.toast);
  const clearToast = useToastStore((s) => s.clearToast);

  // Persist last active project id (does not affect reading preferences).
  useEffect(() => {
    if (!activeProject) return;
    const preferences = usePreferencesStore.getState();
    if (preferences.settings.lastActiveProjectId === activeProject.id) return;
    void preferences.setLastActiveProjectId(activeProject.id);
  }, [activeProject]);

  // Global keyboard shortcuts (editor-scoped formatting keys are handled by CM6).
  useEffect(() => {
    const registry = new ShortcutRegistry();
    registry.register('newNote', () => {
      if (!useWorkspaceStore.getState().activeProject) return;
      setSidebarOpen(true);
      useWorkspaceStore.getState().startDraft('note');
    });
    registry.register('forceSave', () => {
      void useDocumentStore.getState().saveNow();
    });
    registry.register('toggleEditRead', () => {
      const doc = useDocumentStore.getState();
      if (!doc.activeDocument) return;
      doc.setViewMode(doc.viewMode === 'read' ? 'edit' : 'read');
    });
    registry.register('toggleSplit', () => {
      const doc = useDocumentStore.getState();
      if (!doc.activeDocument) return;
      doc.setViewMode(doc.viewMode === 'split' ? 'edit' : 'split');
    });
    registry.register('toggleSidebar', () => {
      setSidebarOpen((open) => !open);
    });
    registry.register('toggleInspector', () => {
      useUiStore.getState().toggleInspector();
    });
    registry.register('createCheckpoint', () => {
      useUiStore.getState().requestCheckpointPrompt();
    });
    registry.register('quickSearch', () => {
      useSearchStore.getState().openModal('project');
    });
    registry.register('fullSearch', () => {
      useSearchStore.getState().openModal('all');
    });
    registry.register('readingPreferences', () => {
      setPreferencesOpen(true);
    });
    registry.register('exportDialog', () => {
      useUiStore.getState().openExportModal();
    });
    registry.register('zoomIn', () => {
      void usePreferencesStore.getState().zoomIn();
    });
    registry.register('zoomOut', () => {
      void usePreferencesStore.getState().zoomOut();
    });
    registry.register('zoomReset', () => {
      void usePreferencesStore.getState().resetZoom();
    });
    return registry.attach(window);
  }, []);

  const activeProjectId = activeProject?.id ?? null;

  // Refresh sync status whenever the active project changes.
  useEffect(() => {
    if (activeProjectId) {
      void useSyncStore.getState().refreshStatus(activeProjectId);
    }
  }, [activeProjectId]);

  // Listen for backend conflict-change events (no-op outside Tauri/jsdom).
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<string>('papyrion://sync-conflicts-changed', (event) => {
          const projectId = typeof event.payload === 'string' ? event.payload : undefined;
          void useSyncStore.getState().handleConflictsChanged(projectId);
        }),
      )
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Scan for crash-recovery entries whenever a project is opened.
  useEffect(() => {
    useExplorerFilterStore.getState().clear();
    if (activeProjectId) {
      void useRecoveryStore.getState().scan(activeProjectId);
    } else {
      useRecoveryStore.getState().reset();
    }
  }, [activeProjectId]);

  // Open the selected Markdown document (flushing any previous one inside the
  // document store) or leave the document store empty for `.excalidraw` boards.
  useEffect(() => {
    if (!activeProjectId) return;
    if (!selectedPath) {
      void (async () => {
        await useDocumentStore.getState().flushActiveDocument();
        useDocumentStore.getState().reset();
      })();
      return;
    }
    if (selectedPath.endsWith('.md') || selectedPath.endsWith('.markdown')) {
      const doc = useDocumentStore.getState();
      if (
        doc.projectId === activeProjectId &&
        doc.path === selectedPath &&
        doc.activeDocument !== null
      ) {
        return;
      }
      void useDocumentStore.getState().openDocument(activeProjectId, selectedPath);
    } else if (selectedPath.endsWith('.excalidraw')) {
      void (async () => {
        await useDocumentStore.getState().flushActiveDocument();
        useDocumentStore.getState().reset();
      })();
    }
  }, [activeProjectId, selectedPath]);

  return (
    <div className="papyrion-app">
      <TopBar
        sidebarOpen={sidebarOpen}
        onToggleSidebar={() => setSidebarOpen((open) => !open)}
        inspectorOpen={inspectorOpen}
        onToggleInspector={toggleInspector}
        onOpenReadingPreferences={() => setPreferencesOpen(true)}
        onOpenSearch={() => useSearchStore.getState().openModal('project')}
        onOpenExport={() => useUiStore.getState().openExportModal()}
      />
      <div className="papyrion-workspace">
        {sidebarOpen ? <Sidebar /> : null}
        <main className="papyrion-main">
          <DocumentWorkspace />
        </main>
        <InspectorDrawer />
      </div>
      <StatusBar />

      <ReadingPreferencesPanel open={preferencesOpen} onClose={() => setPreferencesOpen(false)} />
      <RecoveryModal />
      <QuickSearchModal />
      <ExportModal />
      <ConflictResolutionModal />

      {error ? <Toast message={error} tone="error" onDismiss={clearError} /> : null}
      {toast ? (
        <Toast key={toast.id} message={toast.message} tone={toast.tone} onDismiss={clearToast} />
      ) : null}
    </div>
  );
}

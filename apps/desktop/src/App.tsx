import { useEffect } from 'react';
import { usePreferencesStore } from './stores/usePreferencesStore';
import { useWorkspaceStore } from './stores/useWorkspaceStore';
import { AppShell } from './features/layout/AppShell';
import { useFlushBeforeClose } from './features/reader/DocumentWorkspace';

export function App() {
  useFlushBeforeClose();

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      await usePreferencesStore.getState().loadSettings();
      if (cancelled) return;
      const projects = await useWorkspaceStore.getState().loadProjects();
      if (cancelled) return;
      const lastId = usePreferencesStore.getState().settings.lastActiveProjectId;
      const target = lastId ? projects.find((project) => project.id === lastId) : undefined;
      if (target) {
        await useWorkspaceStore.getState().activateProject(target);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  return <AppShell />;
}

export default App;

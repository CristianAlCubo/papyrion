import { create } from 'zustand';

export type InspectorTab = 'properties' | 'references' | 'history';

export interface UiState {
  inspectorOpen: boolean;
  inspectorTab: InspectorTab;
  quickSearchOpen: boolean;
  quickSearchScope: 'project' | 'all';
  checkpointPromptToken: number;
  exportModalOpen: boolean;
  toggleInspector: () => void;
  setInspectorOpen: (open: boolean) => void;
  setInspectorTab: (tab: InspectorTab) => void;
  openInspector: (tab?: InspectorTab) => void;
  openQuickSearch: (scope?: 'project' | 'all') => void;
  closeQuickSearch: () => void;
  requestCheckpointPrompt: () => void;
  openExportModal: () => void;
  closeExportModal: () => void;
}

export const useUiStore = create<UiState>((set) => ({
  inspectorOpen: true,
  inspectorTab: 'properties',
  quickSearchOpen: false,
  quickSearchScope: 'project',
  checkpointPromptToken: 0,
  exportModalOpen: false,
  toggleInspector: () => set((state) => ({ inspectorOpen: !state.inspectorOpen })),
  setInspectorOpen: (open) => set({ inspectorOpen: open }),
  setInspectorTab: (tab) => set({ inspectorTab: tab }),
  openInspector: (tab) =>
    set((state) => ({
      inspectorOpen: true,
      inspectorTab: tab ?? state.inspectorTab,
    })),
  openQuickSearch: (scope = 'project') =>
    set({ quickSearchOpen: true, quickSearchScope: scope }),
  closeQuickSearch: () => set({ quickSearchOpen: false }),
  requestCheckpointPrompt: () =>
    set((state) => ({
      inspectorOpen: true,
      inspectorTab: 'history',
      checkpointPromptToken: state.checkpointPromptToken + 1,
    })),
  openExportModal: () => set({ exportModalOpen: true }),
  closeExportModal: () => set({ exportModalOpen: false }),
}));

import { create } from 'zustand';
import type { RecoveryEntry, RecoveryResolution } from '@papyrion/shared';
import { getTransport } from '../lib/transport';

export interface RecoveryStoreState {
  projectId: string | null;
  entries: RecoveryEntry[];
  modalOpen: boolean;
  loading: boolean;
  error: string | null;
  scan: (projectId: string) => Promise<void>;
  openModal: () => void;
  closeModal: () => void;
  resolveEntry: (entryId: string, resolution: RecoveryResolution) => Promise<string>;
  reset: () => void;
}

export const useRecoveryStore = create<RecoveryStoreState>((set, get) => ({
  projectId: null,
  entries: [],
  modalOpen: false,
  loading: false,
  error: null,

  scan: async (projectId) => {
    set({ projectId, loading: true, error: null });
    try {
      const entries = await getTransport().scanRecoveryEntries(projectId);
      if (get().projectId !== projectId) return;
      set({
        entries,
        loading: false,
        modalOpen: entries.length > 0 ? true : get().modalOpen && entries.length > 0,
      });
    } catch {
      if (get().projectId !== projectId) return;
      set({ entries: [], loading: false, modalOpen: false });
    }
  },

  openModal: () => set({ modalOpen: true }),
  closeModal: () => set({ modalOpen: false }),

  resolveEntry: async (entryId, resolution) => {
    const projectId = get().projectId;
    if (!projectId) throw new Error('No active project for recovery');
    const result = await getTransport().resolveRecovery(projectId, entryId, resolution);
    const remaining = get().entries.filter((entry) => entry.id !== entryId);
    set({
      entries: remaining,
      modalOpen: remaining.length > 0 ? get().modalOpen : false,
    });
    return result.resolvedPath;
  },

  reset: () =>
    set({
      projectId: null,
      entries: [],
      modalOpen: false,
      loading: false,
      error: null,
    }),
}));

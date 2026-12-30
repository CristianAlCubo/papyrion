import { create } from 'zustand';
import type { SearchFilter } from '@papyrion/shared';

export interface ExplorerFilterState {
  /** The active metadata filter, or null when the tree is unfiltered. */
  filter: SearchFilter | null;
  /** Matching document paths; null means show the full tree. */
  matchedPaths: string[] | null;
  setFiltered: (filter: SearchFilter, matchedPaths: string[]) => void;
  clear: () => void;
}

export const useExplorerFilterStore = create<ExplorerFilterState>((set) => ({
  filter: null,
  matchedPaths: null,
  setFiltered: (filter, matchedPaths) => set({ filter, matchedPaths }),
  clear: () => set({ filter: null, matchedPaths: null }),
}));

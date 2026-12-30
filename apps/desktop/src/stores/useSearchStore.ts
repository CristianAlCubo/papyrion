import { create } from 'zustand';
import type { MetadataFacets, SearchHit, SearchQuery } from '@papyrion/shared';
import { errorMessage, getTransport } from '../lib/transport';

export type SearchScope = 'project' | 'all';

export interface SearchFilters {
  tag?: string;
  status?: string;
  customKey?: string;
  customValue?: string;
}

export interface SearchState {
  open: boolean;
  scope: SearchScope;
  text: string;
  filters: SearchFilters;
  hits: SearchHit[];
  loading: boolean;
  error: string | null;
  selectedIndex: number;
  facets: MetadataFacets;
  facetsProjectId: string | null;

  openModal: (scope?: SearchScope) => void;
  closeModal: () => void;
  setScope: (scope: SearchScope) => void;
  setText: (text: string) => void;
  setFilters: (patch: Partial<SearchFilters>) => void;
  clearFilters: () => void;
  setSelectedIndex: (index: number) => void;
  loadFacets: (projectId: string | null) => Promise<void>;
  runSearch: (activeProjectId: string | null) => Promise<void>;
  reset: () => void;
}

const EMPTY_FACETS: MetadataFacets = { tags: [], statuses: [], customKeys: [] };

let searchGeneration = 0;

export function hasActiveFilters(filters: SearchFilters): boolean {
  return Boolean(
    filters.tag ||
      filters.status ||
      (filters.customKey && filters.customValue),
  );
}

export function buildSearchQuery(
  text: string,
  scope: SearchScope,
  activeProjectId: string | null,
  filters: SearchFilters,
): SearchQuery | null {
  const trimmed = text.trim();
  if (!trimmed && !hasActiveFilters(filters)) return null;
  return {
    text: trimmed,
    filter: {
      projectIds: scope === 'all' ? ['*'] : activeProjectId ? [activeProjectId] : [],
      tags: filters.tag ? [filters.tag] : undefined,
      status: filters.status || undefined,
      customProperty:
        filters.customKey && filters.customValue
          ? { key: filters.customKey, value: filters.customValue }
          : undefined,
    },
    limit: 50,
  };
}

const initialState = {
  open: false,
  scope: 'project' as SearchScope,
  text: '',
  filters: {} as SearchFilters,
  hits: [] as SearchHit[],
  loading: false,
  error: null as string | null,
  selectedIndex: 0,
  facets: EMPTY_FACETS,
  facetsProjectId: null as string | null,
};

export const useSearchStore = create<SearchState>((set, get) => ({
  ...initialState,

  openModal: (scope = 'project') =>
    set({ open: true, scope, selectedIndex: 0 }),
  closeModal: () => set({ open: false }),
  setScope: (scope) => set({ scope, selectedIndex: 0 }),
  setText: (text) => set({ text, selectedIndex: 0 }),
  setFilters: (patch) =>
    set((state) => ({
      filters: { ...state.filters, ...patch },
      selectedIndex: 0,
    })),
  clearFilters: () => set({ filters: {}, selectedIndex: 0 }),
  setSelectedIndex: (index) => set({ selectedIndex: index }),

  loadFacets: async (projectId) => {
    if (!projectId) {
      set({ facets: EMPTY_FACETS, facetsProjectId: null });
      return;
    }
    if (get().facetsProjectId === projectId) return;
    try {
      const facets = await getTransport().listMetadataFacets(projectId);
      set({ facets, facetsProjectId: projectId });
    } catch {
      set({ facets: EMPTY_FACETS, facetsProjectId: projectId });
    }
  },

  runSearch: async (activeProjectId) => {
    const { text, scope, filters } = get();
    const query = buildSearchQuery(text, scope, activeProjectId, filters);
    const generation = ++searchGeneration;
    if (!query) {
      set({ hits: [], loading: false, error: null, selectedIndex: 0 });
      return;
    }
    set({ loading: true, error: null });
    try {
      const hits = await getTransport().searchDocuments(query);
      if (generation !== searchGeneration) return;
      set({ hits, loading: false, selectedIndex: 0 });
    } catch (error) {
      if (generation !== searchGeneration) return;
      set({ hits: [], loading: false, error: errorMessage(error) });
    }
  },

  reset: () => {
    searchGeneration += 1;
    set({ ...initialState });
  },
}));

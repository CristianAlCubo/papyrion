import { create } from 'zustand';
import type {
  ProjectSummary,
  SyncConflictStrategy,
  SyncRunSummary,
  SyncStateStatus,
  SyncStatusPayload,
} from '@papyrion/shared';
import { errorMessage, getTransport } from '../lib/transport';
import { useDocumentStore } from './useDocumentStore';
import { useWorkspaceStore } from './useWorkspaceStore';

export interface ConnectRemoteInput {
  serverUrl: string;
  token: string;
  remoteProjectId: string;
  localCachePath: string;
}

function localOnlyStatus(projectId: string): SyncStatusPayload {
  return {
    projectId,
    status: 'local_only',
    conflictCount: 0,
    conflicts: [],
    pendingUploads: 0,
  };
}

export interface SyncStoreState {
  statusByProject: Record<string, SyncStatusPayload>;
  summary: SyncRunSummary | null;
  syncing: boolean;
  error: string | null;
  conflictModalOpen: boolean;
  selectedConflictId: string | null;

  connectRemoteProject: (input: ConnectRemoteInput) => Promise<ProjectSummary>;
  refreshStatus: (projectId: string) => Promise<void>;
  syncNow: (projectId: string) => Promise<SyncRunSummary | null>;
  resolveConflict: (
    projectId: string,
    conflictId: string,
    strategy: SyncConflictStrategy,
    mergedContent?: string,
  ) => Promise<void>;
  handleConflictsChanged: (projectId?: string) => Promise<void>;
  openConflictModal: (conflictId?: string) => void;
  closeConflictModal: () => void;
  selectConflict: (conflictId: string | null) => void;
  clearError: () => void;
  reset: () => void;
}

const initialState = {
  statusByProject: {} as Record<string, SyncStatusPayload>,
  summary: null as SyncRunSummary | null,
  syncing: false,
  error: null as string | null,
  conflictModalOpen: false,
  selectedConflictId: null as string | null,
};

function projectModeLookup(projectId: string): ProjectSummary | undefined {
  const workspace = useWorkspaceStore.getState();
  if (workspace.activeProject?.id === projectId) return workspace.activeProject;
  return workspace.projects.find((project) => project.id === projectId);
}

export const useSyncStore = create<SyncStoreState>((set, get) => ({
  ...initialState,

  connectRemoteProject: async (input) => {
    set({ syncing: true, error: null });
    try {
      const project = await getTransport().connectRemoteProject(
        input.serverUrl.trim(),
        input.token.trim(),
        input.remoteProjectId.trim(),
        input.localCachePath.trim(),
      );
      const workspace = useWorkspaceStore.getState();
      await workspace.loadProjects();
      const latestWorkspace = useWorkspaceStore.getState();
      const listed =
        latestWorkspace.projects.find((candidate) => candidate.id === project.id) ?? project;
      await latestWorkspace.activateProject(listed);
      await get().refreshStatus(listed.id);
      set({ syncing: false });
      return listed;
    } catch (error) {
      set({ syncing: false, error: errorMessage(error) });
      throw error;
    }
  },

  refreshStatus: async (projectId) => {
    if (!projectId) return;
    const known = projectModeLookup(projectId);
    if (known?.mode === 'local') {
      set({
        statusByProject: {
          ...get().statusByProject,
          [projectId]: localOnlyStatus(projectId),
        },
      });
      return;
    }
    try {
      const payload = await getTransport().getSyncStatus(projectId);
      set({
        statusByProject: {
          ...get().statusByProject,
          [projectId]: payload,
        },
      });
    } catch (error) {
      const existing = get().statusByProject[projectId];
      if (existing) {
        // Do not wipe an existing status on a transient refresh failure.
        return;
      }
      set({
        statusByProject: {
          ...get().statusByProject,
          [projectId]: {
            projectId,
            status: 'offline',
            conflictCount: 0,
            conflicts: [],
            pendingUploads: 0,
            message: errorMessage(error),
          },
        },
      });
    }
  },

  syncNow: async (projectId) => {
    if (!projectId) return null;
    set({ syncing: true, error: null });
    try {
      // Flush pending local edits first so they participate in this sync cycle.
      try {
        await useDocumentStore.getState().flushActiveDocument();
      } catch {
        // Flush failures surface through the document store, not sync.
      }
      const summary = await getTransport().syncProjectNow(projectId);
      const previous = get().statusByProject[projectId];
      const optimistic: SyncStatusPayload = previous
        ? {
            ...previous,
            status: summary.status,
            lastSyncedAt: summary.completedAt,
            lastSyncedRev: summary.lastSyncedRev,
            conflictCount: Math.max(previous.conflictCount, summary.conflicts),
            message: summary.message,
          }
        : {
            projectId,
            status: summary.status,
            lastSyncedAt: summary.completedAt,
            lastSyncedRev: summary.lastSyncedRev,
            conflictCount: summary.conflicts,
            conflicts: [],
            pendingUploads: 0,
            message: summary.message,
          };
      set({
        summary,
        statusByProject: {
          ...get().statusByProject,
          [projectId]: optimistic,
        },
      });
      await get().refreshStatus(projectId);
      if (summary.pulled > 0 || summary.deletedLocal > 0) {
        const workspace = useWorkspaceStore.getState();
        if (workspace.activeProject?.id === projectId) {
          await workspace.refreshTree();
        }
        const doc = useDocumentStore.getState();
        if (doc.projectId === projectId && doc.path) {
          await doc.reloadFromDisk();
        }
      }
      set({ syncing: false });
      return summary;
    } catch (error) {
      set({ syncing: false, error: errorMessage(error) });
      return null;
    }
  },

  resolveConflict: async (projectId, conflictId, strategy, mergedContent) => {
    if (!projectId) throw new Error('No active project for conflict resolution');
    set({ syncing: true, error: null });
    const previous = get().statusByProject[projectId];
    const conflict = previous?.conflicts.find((entry) => entry.id === conflictId);
    try {
      await getTransport().resolveSyncConflict(
        projectId,
        conflictId,
        strategy,
        mergedContent,
      );

      // Optimistically remove the resolved conflict so the UI stays responsive
      // even if a follow-up status refresh fails.
      if (previous) {
        const remaining = previous.conflicts.filter((entry) => entry.id !== conflictId);
        const nextStatus: SyncStateStatus =
          remaining.length > 0 ? 'conflicts' : 'synced';
        set({
          statusByProject: {
            ...get().statusByProject,
            [projectId]: {
              ...previous,
              conflicts: remaining,
              conflictCount: remaining.length,
              status: nextStatus,
            },
          },
          selectedConflictId:
            get().selectedConflictId === conflictId ? null : get().selectedConflictId,
        });
        if (remaining.length === 0) {
          set({ conflictModalOpen: false, selectedConflictId: null });
        }
      }

      await get().refreshStatus(projectId);
      const latest = get().statusByProject[projectId];
      if (!latest || latest.conflicts.length === 0) {
        set({ conflictModalOpen: false, selectedConflictId: null });
      }

      const workspace = useWorkspaceStore.getState();
      if (workspace.activeProject?.id === projectId) {
        await workspace.refreshTree();
      }

      const doc = useDocumentStore.getState();
      const conflictPath = conflict?.path;
      if (
        doc.projectId === projectId &&
        doc.path &&
        (conflictPath === undefined || doc.path === conflictPath)
      ) {
        await doc.reloadFromDisk();
      }
      set({ syncing: false });
    } catch (error) {
      set({ syncing: false, error: errorMessage(error) });
      throw error;
    }
  },

  handleConflictsChanged: async (projectId) => {
    const targetProjectId =
      projectId ?? useWorkspaceStore.getState().activeProject?.id ?? null;
    if (!targetProjectId) return;
    await get().refreshStatus(targetProjectId);
  },

  openConflictModal: (conflictId) =>
    set({ conflictModalOpen: true, selectedConflictId: conflictId ?? null }),
  closeConflictModal: () => set({ conflictModalOpen: false }),
  selectConflict: (conflictId) => set({ selectedConflictId: conflictId }),
  clearError: () => set({ error: null }),

  reset: () => set({ ...initialState }),
}));

// Pure autosave state machine (`docs/STORAGE_AND_RECOVERY.md §3`).

export type SaveStatus = 'saved' | 'unsaved' | 'saving' | 'error';

export type AutosaveEvent =
  | { type: 'EDIT' }
  | { type: 'SAVE_STARTED' }
  | { type: 'SAVE_SUCCEEDED' }
  | { type: 'SAVE_FAILED'; error: string }
  | { type: 'RETRY' };

export interface AutosaveState {
  status: SaveStatus;
  dirtyDuringSave: boolean;
  lastError: string | null;
  /** True when SAVE_SUCCEEDED occurred while dirtyDuringSave was set. */
  shouldReschedule: boolean;
  saveAttempt: number;
}

export const initialState: AutosaveState = {
  status: 'saved',
  dirtyDuringSave: false,
  lastError: null,
  shouldReschedule: false,
  saveAttempt: 0,
};

export function autosaveReducer(state: AutosaveState, event: AutosaveEvent): AutosaveState {
  switch (event.type) {
    case 'EDIT':
      if (state.status === 'saving') {
        return {
          ...state,
          status: 'saving',
          dirtyDuringSave: true,
          lastError: null,
          shouldReschedule: false,
        };
      }
      return {
        ...state,
        status: 'unsaved',
        lastError: null,
        shouldReschedule: false,
      };

    case 'SAVE_STARTED':
      if (state.status !== 'unsaved' && state.status !== 'error') {
        return state;
      }
      return {
        ...state,
        status: 'saving',
        dirtyDuringSave: false,
        shouldReschedule: false,
        saveAttempt: state.saveAttempt + 1,
      };

    case 'SAVE_SUCCEEDED':
      if (state.dirtyDuringSave) {
        return {
          ...state,
          status: 'unsaved',
          dirtyDuringSave: false,
          lastError: null,
          shouldReschedule: true,
        };
      }
      return {
        ...state,
        status: 'saved',
        dirtyDuringSave: false,
        lastError: null,
        shouldReschedule: false,
      };

    case 'SAVE_FAILED':
      return {
        ...state,
        status: 'error',
        dirtyDuringSave: false,
        lastError: event.error,
        shouldReschedule: false,
      };

    case 'RETRY':
      if (state.status !== 'error') {
        return state;
      }
      return {
        ...state,
        status: 'unsaved',
        lastError: null,
        shouldReschedule: false,
      };

    default:
      return state;
  }
}

export function saveStatusLabel(status: SaveStatus): string {
  switch (status) {
    case 'saved':
      return 'Saved';
    case 'unsaved':
      return 'Unsaved Changes';
    case 'saving':
      return 'Saving...';
    case 'error':
      return 'Save Error';
  }
}

export function saveStatusToken(status: SaveStatus): string {
  switch (status) {
    case 'saved':
      return '--color-accent-sage';
    case 'unsaved':
      return '--color-accent-copper';
    case 'saving':
      return '--color-accent-slate';
    case 'error':
      return '--color-danger';
  }
}

/** Returns whether a debounced save should be scheduled for this state. */
export function shouldScheduleSave(state: AutosaveState): boolean {
  return state.status === 'unsaved' || state.shouldReschedule;
}

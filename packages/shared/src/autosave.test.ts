import { describe, expect, it } from 'vitest';
import {
  autosaveReducer,
  initialState,
  saveStatusLabel,
  shouldScheduleSave,
} from './autosave';

describe('autosave state machine', () => {
  it('transitions saved -> unsaved -> saving -> saved', () => {
    let state = initialState;
    expect(state.status).toBe('saved');

    state = autosaveReducer(state, { type: 'EDIT' });
    expect(state.status).toBe('unsaved');
    expect(shouldScheduleSave(state)).toBe(true);

    state = autosaveReducer(state, { type: 'SAVE_STARTED' });
    expect(state.status).toBe('saving');

    state = autosaveReducer(state, { type: 'SAVE_SUCCEEDED' });
    expect(state.status).toBe('saved');
    expect(state.lastError).toBeNull();
    expect(shouldScheduleSave(state)).toBe(false);
  });

  it('handles edit during save race: saving -> EDIT -> SAVE_SUCCEEDED -> unsaved', () => {
    let state = autosaveReducer(initialState, { type: 'EDIT' });
    state = autosaveReducer(state, { type: 'SAVE_STARTED' });
    state = autosaveReducer(state, { type: 'EDIT' });
    expect(state.status).toBe('saving');
    expect(state.dirtyDuringSave).toBe(true);

    state = autosaveReducer(state, { type: 'SAVE_SUCCEEDED' });
    expect(state.status).toBe('unsaved');
    expect(state.dirtyDuringSave).toBe(false);
    expect(state.shouldReschedule).toBe(true);
    expect(shouldScheduleSave(state)).toBe(true);

    state = autosaveReducer(state, { type: 'SAVE_STARTED' });
    state = autosaveReducer(state, { type: 'SAVE_SUCCEEDED' });
    expect(state.status).toBe('saved');
    expect(state.shouldReschedule).toBe(false);
  });

  it('handles save failure and retry', () => {
    let state = autosaveReducer(initialState, { type: 'EDIT' });
    state = autosaveReducer(state, { type: 'SAVE_STARTED' });
    state = autosaveReducer(state, { type: 'SAVE_FAILED', error: 'disk full' });
    expect(state.status).toBe('error');
    expect(state.lastError).toBe('disk full');
    expect(saveStatusLabel(state.status)).toBe('Save Error');

    state = autosaveReducer(state, { type: 'RETRY' });
    expect(state.status).toBe('unsaved');
    expect(state.lastError).toBeNull();

    state = autosaveReducer(state, { type: 'SAVE_STARTED' });
    expect(state.saveAttempt).toBe(2);
    state = autosaveReducer(state, { type: 'SAVE_SUCCEEDED' });
    expect(state.status).toBe('saved');
  });

  it('keeps dirty state when save fails', () => {
    let state = autosaveReducer(initialState, { type: 'EDIT' });
    state = autosaveReducer(state, { type: 'SAVE_STARTED' });
    state = autosaveReducer(state, { type: 'SAVE_FAILED', error: 'io' });
    expect(state.status).toBe('error');
    expect(shouldScheduleSave(state)).toBe(false);
    expect(saveStatusLabel('saved')).toBe('Saved');
    expect(saveStatusLabel('unsaved')).toBe('Unsaved Changes');
    expect(saveStatusLabel('saving')).toBe('Saving...');
  });
});

import { isTauriRuntime } from './transport';

export const UI_ZOOM_MIN = 0.5;
export const UI_ZOOM_MAX = 2.0;
export const UI_ZOOM_STEP = 0.1;

export function clampUiZoom(value: number): number {
  if (!Number.isFinite(value)) return 1;
  const clamped = Math.min(UI_ZOOM_MAX, Math.max(UI_ZOOM_MIN, value));
  return Math.round(clamped * 100) / 100;
}

/**
 * Scales the whole interface with the webview's native zoom, so layout,
 * viewport units and pointer coordinates stay consistent. No-op outside Tauri.
 */
export function applyUiZoom(zoom: number): void {
  if (!isTauriRuntime()) return;
  void import('@tauri-apps/api/webview')
    .then(({ getCurrentWebview }) => getCurrentWebview().setZoom(clampUiZoom(zoom)))
    .catch((error: unknown) => console.error('Could not apply interface zoom', error));
}

import { isTauriRuntime } from './transport';

/** Native folder picker via tauri-plugin-dialog. Returns null in browser/test env. */
export async function pickDirectory(title = 'Select folder'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const selected = await open({ directory: true, multiple: false, title });
  return typeof selected === 'string' ? selected : null;
}

/** Native file picker via tauri-plugin-dialog. Returns null in browser/test env. */
export async function pickFile(title = 'Select file'): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const selected = await open({ directory: false, multiple: false, title });
  return typeof selected === 'string' ? selected : null;
}

export interface SavePathDialogOptions {
  defaultPath?: string;
  filters?: Array<{ name: string; extensions: string[] }>;
}

/** Native save dialog via tauri-plugin-dialog. Returns null in browser/test env. */
export async function pickSavePath(
  title = 'Save file',
  options: SavePathDialogOptions = {},
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const selected = await save({
    title,
    ...(options.defaultPath ? { defaultPath: options.defaultPath } : {}),
    ...(options.filters ? { filters: options.filters } : {}),
  });
  return typeof selected === 'string' ? selected : null;
}

import { EditorSelection } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { AssetImportResult } from '@papyrion/shared';
import { errorMessage, getTransport } from '../../lib/transport';
import { pickFile } from '../../lib/dialogs';
import { baseName, fileStem } from '../../lib/pathUtils';
import { useDocumentStore } from '../../stores/useDocumentStore';

export interface MediaInput {
  sourceFilePath?: string;
  fileName: string;
  bytes?: Uint8Array;
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const chunk = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
    let piece = '';
    for (let j = 0; j < chunk.length; j += 1) {
      piece += String.fromCharCode(chunk[j] ?? 0);
    }
    binary += piece;
  }
  return btoa(binary);
}

function escapeAlt(text: string): string {
  return text.replace(/[[\]()]/g, '').trim();
}

/**
 * Builds portable relative Markdown for an imported asset.
 * - images/GIF/video/audio -> `![alt](relative/path)`
 * - attachments -> `[filename](relative/path)`
 */
export function buildMediaMarkdown(result: AssetImportResult, fallbackName?: string): string {
  const assetName = baseName(result.assetRelPath);
  const alt = escapeAlt(fileStem(assetName) || fallbackName || 'media') || 'media';
  if (result.kind === 'other') {
    return `[${assetName}](${result.markdownRelPath})`;
  }
  return `![${alt}](${result.markdownRelPath})`;
}

export function insertTextAtCursor(view: EditorView, text: string): void {
  const main = view.state.selection.main;
  view.dispatch({
    changes: { from: main.from, to: main.to, insert: text },
    selection: EditorSelection.cursor(main.from + text.length),
    scrollIntoView: true,
    userEvent: 'input',
  });
}

export async function importAndInsertMedia(
  view: EditorView,
  projectId: string,
  docPath: string,
  inputs: MediaInput[],
  onError?: (message: string) => void,
  onSuccess?: () => void,
): Promise<boolean> {
  let allOk = true;
  for (const input of inputs) {
    try {
      const bytesBase64 = input.bytes ? bytesToBase64(input.bytes) : undefined;
      const result = await getTransport().importAsset(
        projectId,
        input.bytes ? undefined : input.sourceFilePath,
        input.fileName,
        bytesBase64,
        docPath,
      );
      insertTextAtCursor(view, buildMediaMarkdown(result, input.fileName));
      onSuccess?.();
    } catch (error) {
      allOk = false;
      onError?.(errorMessage(error));
    }
  }
  return allOk;
}

export async function fileToMediaInput(file: File): Promise<MediaInput> {
  const buffer = await file.arrayBuffer();
  return {
    fileName: file.name || 'asset',
    bytes: new Uint8Array(buffer),
  };
}

/** Toolbar action: pick a local file via the native dialog and import it. */
export async function handleInsertMediaClick(
  view: EditorView,
  onError?: (message: string) => void,
  onSuccess?: () => void,
): Promise<void> {
  const store = useDocumentStore.getState();
  if (!store.projectId || !store.path) {
    onError?.('Open a Markdown document before inserting media.');
    return;
  }
  const selectedPath = await pickFile('Insert media');
  if (!selectedPath) return;
  const fileName = baseName(selectedPath.replace(/\\/g, '/'));
  await importAndInsertMedia(
    view,
    store.projectId,
    store.path,
    [{ sourceFilePath: selectedPath, fileName }],
    onError,
    onSuccess,
  );
}

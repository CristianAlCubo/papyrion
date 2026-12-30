import type { Completion, CompletionContext, CompletionResult } from '@codemirror/autocomplete';
import type { EditorView } from '@codemirror/view';
import type { NoteCompletion } from '@papyrion/shared';
import { getTransport } from '../../lib/transport';
import { baseName, fileStem } from '../../lib/pathUtils';

export interface WikilinkCompletionOptions {
  /** Returns the active project id (may be null before a project opens). */
  getProjectId: () => string | null;
  /** Optional override for tests. */
  listCompletions?: (projectId: string, query: string) => Promise<NoteCompletion[]>;
  maxResults?: number;
}

const WIKILINK_PATTERN = /(!?)\[\[([^\[\]|\n]*)$/;

export interface WikilinkMatch {
  isEmbed: boolean;
  query: string;
  from: number;
}

/** Matches an in-progress `[[query` or `![[query` before the cursor. */
export function matchWikilinkContext(lineBeforeCursor: string): WikilinkMatch | null {
  const match = WIKILINK_PATTERN.exec(lineBeforeCursor);
  if (!match) return null;
  const query = match[2] ?? '';
  return {
    isEmbed: match[1] === '!',
    query,
    from: lineBeforeCursor.length - query.length,
  };
}

/** Builds the text inserted inside `[[…]]` for a completion item. */
export function buildWikilinkInsertion(item: NoteCompletion): string {
  const path = item.path;
  const stem = fileStem(path);
  const title = (item.title ?? '').trim();
  if (title && title !== stem && title !== baseName(path) && title !== path) {
    return `${path}|${title}`;
  }
  return path;
}

export function createWikilinkCompletionSource(options: WikilinkCompletionOptions) {
  const cache = new Map<string, NoteCompletion[]>();
  const inFlight = new Map<string, Promise<NoteCompletion[]>>();
  const maxResults = options.maxResults ?? 20;

  const fetchCompletions = (projectId: string, query: string): Promise<NoteCompletion[]> => {
    const key = `${projectId}\u0000${query}`;
    const cached = cache.get(key);
    if (cached) return Promise.resolve(cached);
    const pending = inFlight.get(key);
    if (pending) return pending;
    const list = options.listCompletions ?? ((pid, q) => getTransport().listNoteCompletions(pid, q));
    const request = list(projectId, query)
      .then((results) => {
        cache.set(key, results);
        if (cache.size > 200) {
          const firstKey = cache.keys().next().value;
          if (firstKey !== undefined) cache.delete(firstKey);
        }
        return results;
      })
      .catch(() => [])
      .finally(() => {
        inFlight.delete(key);
      });
    inFlight.set(key, request);
    return request;
  };

  return async function wikilinkCompletionSource(
    context: CompletionContext,
  ): Promise<CompletionResult | null> {
    const projectId = options.getProjectId();
    if (!projectId) return null;
    const line = context.state.doc.lineAt(context.pos);
    const before = line.text.slice(0, context.pos - line.from);
    const match = matchWikilinkContext(before);
    if (!match) return null;

    const items = await fetchCompletions(projectId, match.query);
    if (items.length === 0) return null;

    const from = line.from + match.from;
    const completionOptions: Completion[] = items.slice(0, maxResults).map((item) => {
      const label = item.title || fileStem(item.path) || baseName(item.path);
      return {
        label,
        detail: item.path,
        type: 'note',
        apply: (view: EditorView, _completion: Completion, applyFrom: number, applyTo: number) => {
          const insertion = buildWikilinkInsertion(item);
          const after = view.state.doc.sliceString(
            applyTo,
            Math.min(view.state.doc.length, applyTo + 2),
          );
          const closing = after === ']]' ? '' : after.startsWith(']') ? ']' : ']]';
          const insertText = `${insertion}${closing}`;
          view.dispatch({
            changes: { from: applyFrom, to: applyTo, insert: insertText },
            selection: { anchor: applyFrom + insertText.length },
            scrollIntoView: true,
            userEvent: 'input.complete',
          });
        },
      };
    });

    return {
      from,
      options: completionOptions,
      validFor: /^[^\[\]|\n]*$/,
    };
  };
}

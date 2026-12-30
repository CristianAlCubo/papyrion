import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { EditorSelection, EditorState, Prec, RangeSetBuilder } from '@codemirror/state';
import type { Extension } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  drawSelection,
  dropCursor,
  highlightActiveLine,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  placeholder as cmPlaceholder,
} from '@codemirror/view';
import type { DecorationSet, ViewUpdate } from '@codemirror/view';
import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from '@codemirror/commands';
import {
  HighlightStyle,
  bracketMatching,
  indentOnInput,
  syntaxHighlighting,
} from '@codemirror/language';
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { languages } from '@codemirror/language-data';
import {
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completionKeymap,
} from '@codemirror/autocomplete';
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
import { tags as t } from '@lezer/highlight';
import { createWikilinkCompletionSource } from './wikilinkCompletion';
import { livePreviewExtension, refreshLivePreview } from './livePreview';
import { fileToMediaInput, importAndInsertMedia } from './mediaInsert';
import { baseName } from '../../lib/pathUtils';
import { isTauriRuntime } from '../../lib/transport';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { useI18n } from '../../i18n/useI18n';

// ---------------------------------------------------------------------------
// Formatting commands (exported for FormattingBar + CodeMirror keymap)
// ---------------------------------------------------------------------------

function toggleSurround(view: EditorView, marker: string): boolean {
  const { state } = view;
  const spec = state.changeByRange((range) => {
    const selected = state.sliceDoc(range.from, range.to);
    const before = state.sliceDoc(Math.max(0, range.from - marker.length), range.from);
    const after = state.sliceDoc(
      range.to,
      Math.min(state.doc.length, range.to + marker.length),
    );
    if (before === marker && after === marker) {
      return {
        changes: [
          { from: range.from - marker.length, to: range.from, insert: '' },
          { from: range.to, to: range.to + marker.length, insert: '' },
        ],
        range: EditorSelection.range(range.from - marker.length, range.to - marker.length),
      };
    }
    return {
      changes: [{ from: range.from, to: range.to, insert: `${marker}${selected}${marker}` }],
      range: EditorSelection.range(range.from + marker.length, range.to + marker.length),
    };
  });
  view.dispatch(
    state.update(spec, { scrollIntoView: true, userEvent: 'input.format' }),
  );
  return true;
}

export function toggleBold(view: EditorView): boolean {
  return toggleSurround(view, '**');
}

export function toggleItalic(view: EditorView): boolean {
  return toggleSurround(view, '*');
}

export function toggleInlineCode(view: EditorView): boolean {
  return toggleSurround(view, '`');
}

export function insertLink(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  const text = state.sliceDoc(range.from, range.to) || 'link text';
  const insert = `[${text}](url)`;
  const urlStart = range.from + text.length + 3;
  view.dispatch(
    state.update({
      changes: { from: range.from, to: range.to, insert },
      selection: EditorSelection.range(urlStart, urlStart + 3),
      scrollIntoView: true,
      userEvent: 'input.format',
    }),
  );
  return true;
}

export function insertCodeBlock(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  const selected = state.sliceDoc(range.from, range.to);
  if (selected.length > 0) {
    const insert = `\`\`\`\n${selected}\n\`\`\``;
    view.dispatch(
      state.update({
        changes: { from: range.from, to: range.to, insert },
        selection: EditorSelection.cursor(range.from + insert.length),
        scrollIntoView: true,
        userEvent: 'input.format',
      }),
    );
    return true;
  }
  const insert = '```\n\n```';
  view.dispatch(
    state.update({
      changes: { from: range.from, to: range.to, insert },
      selection: EditorSelection.cursor(range.from + 4),
      scrollIntoView: true,
      userEvent: 'input.format',
    }),
  );
  return true;
}

export function insertMathBlock(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  const insert = '$$\n\n$$';
  view.dispatch(
    state.update({
      changes: { from: range.from, to: range.to, insert },
      selection: EditorSelection.cursor(range.from + 3),
      scrollIntoView: true,
      userEvent: 'input.format',
    }),
  );
  return true;
}

export function setHeading(view: EditorView, level: 1 | 2 | 3 | 4 | 5 | 6): boolean {
  const { state } = view;
  const range = state.selection.main;
  const line = state.doc.lineAt(range.from);
  const existing = line.text.match(/^(\s*)(#{1,6})\s+(.*)$/);
  let newText: string;
  if (existing && existing[2]?.length === level) {
    newText = `${existing[1] ?? ''}${existing[3] ?? ''}`;
  } else {
    const stripped = line.text.replace(/^\s*#{1,6}\s+/, '');
    newText = `${'#'.repeat(level)} ${stripped}`;
  }
  view.dispatch(
    state.update({
      changes: { from: line.from, to: line.to, insert: newText },
      selection: EditorSelection.cursor(line.from + newText.length),
      scrollIntoView: true,
      userEvent: 'input.format',
    }),
  );
  return true;
}

export function toggleChecklist(view: EditorView): boolean {
  const { state } = view;
  const range = state.selection.main;
  const line = state.doc.lineAt(range.from);
  let newText: string;
  if (/^\s*- \[ \] /.test(line.text)) {
    newText = line.text.replace(/^(\s*)- \[ \] /, '$1- [x] ');
  } else if (/^\s*- \[[xX]\] /.test(line.text)) {
    newText = line.text.replace(/^(\s*)- \[[xX]\] /, '$1- [ ] ');
  } else {
    newText = line.text.replace(/^(\s*)(?:[-*+]\s+)?/, '$1- [ ] ');
    if (newText === line.text) newText = `- [ ] ${line.text}`;
  }
  view.dispatch(
    state.update({
      changes: { from: line.from, to: line.to, insert: newText },
      selection: EditorSelection.cursor(line.from + newText.length),
      scrollIntoView: true,
      userEvent: 'input.format',
    }),
  );
  return true;
}

// ---------------------------------------------------------------------------
// Math highlight decoration ($..$ and $$..$$)
// ---------------------------------------------------------------------------

const mathMark = Decoration.mark({ class: 'cm-papyrion-math' });

function buildMathDecorations(view: EditorView): DecorationSet {
  const ranges: Array<{ from: number; to: number }> = [];
  for (const { from, to } of view.visibleRanges) {
    const text = view.state.sliceDoc(from, to);
    const pattern = /\$\$[\s\S]*?\$\$|\$[^$\n]+\$/g;
    let match: RegExpExecArray | null = pattern.exec(text);
    while (match !== null) {
      if (match[0].length > 0) {
        ranges.push({ from: from + match.index, to: from + match.index + match[0].length });
      }
      match = pattern.exec(text);
    }
  }
  ranges.sort((a, b) => a.from - b.from || a.to - b.to);
  const builder = new RangeSetBuilder<Decoration>();
  let lastTo = -1;
  for (const range of ranges) {
    if (range.from < lastTo) continue;
    builder.add(range.from, range.to, mathMark);
    lastTo = range.to;
  }
  return builder.finish();
}

const mathHighlightPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = buildMathDecorations(view);
    }
    update(update: ViewUpdate) {
      if (update.docChanged || update.viewportChanged) {
        this.decorations = buildMathDecorations(update.view);
      }
    }
  },
  { decorations: (value) => value.decorations },
);

// ---------------------------------------------------------------------------
// Ink & Copper CodeMirror theme (CSS-variable driven, theme-reactive)
// ---------------------------------------------------------------------------

const inkCopperTheme = EditorView.theme({
  '&': {
    height: '100%',
    backgroundColor: 'var(--color-bg-app)',
    color: 'var(--color-text-primary)',
    fontSize: 'calc(16px * var(--note-zoom, 1))',
  },
  '&.cm-focused': {
    outline: 'none',
  },
  '.cm-scroller': {
    fontFamily: 'var(--font-editorial)',
    lineHeight: '1.75',
    overflow: 'auto',
    padding: '1rem 0 6rem',
  },
  '.cm-content': {
    caretColor: 'var(--color-accent-copper)',
    padding: '0 2rem',
    maxWidth: '860px',
    margin: '0 auto',
  },
  '.cm-line': {
    padding: '0',
  },
  '.cm-gutters': {
    backgroundColor: 'var(--color-bg-app)',
    color: 'var(--color-text-muted)',
    border: 'none',
    fontFamily: 'var(--font-mono)',
    fontSize: '11px',
  },
  '.cm-activeLine': {
    backgroundColor: 'var(--color-bg-surface)',
  },
  '.cm-activeLineGutter': {
    backgroundColor: 'transparent',
    color: 'var(--color-text-secondary)',
  },
  '.cm-cursor, .cm-dropCursor': {
    borderLeftColor: 'var(--color-accent-copper)',
  },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection':
    {
      backgroundColor: 'var(--color-accent-copper-subtle)',
    },
  '.cm-selectionMatch': {
    backgroundColor: 'var(--color-accent-slate-subtle)',
  },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': {
    backgroundColor: 'var(--color-bg-active)',
    color: 'var(--color-accent-copper)',
  },
  '.cm-papyrion-math': {
    color: 'var(--color-accent-slate)',
    backgroundColor: 'var(--color-accent-slate-subtle)',
    borderRadius: 'var(--radius-xs)',
  },
  '.cm-placeholder': {
    color: 'var(--color-text-muted)',
  },
  '.cm-tooltip': {
    backgroundColor: 'var(--color-bg-elevated)',
    color: 'var(--color-text-primary)',
    border: '1px solid var(--color-border)',
    borderRadius: 'var(--radius-sm)',
    boxShadow: 'var(--shadow-popover)',
  },
  '.cm-panels': {
    backgroundColor: 'var(--color-bg-surface)',
    color: 'var(--color-text-primary)',
  },
});

const inkCopperHighlight = HighlightStyle.define([
  { tag: t.heading1, color: 'var(--color-accent-copper)', fontWeight: '700', fontSize: '1.55em' },
  { tag: t.heading2, color: 'var(--color-accent-copper)', fontWeight: '700', fontSize: '1.3em' },
  {
    tag: [t.heading3, t.heading4, t.heading5, t.heading6],
    color: 'var(--color-text-primary)',
    fontWeight: '600',
  },
  { tag: t.strong, fontWeight: '700', color: 'var(--color-text-primary)' },
  { tag: t.emphasis, fontStyle: 'italic' },
  {
    tag: t.monospace,
    fontFamily: 'var(--font-mono)',
    color: 'var(--color-accent-sage)',
  },
  { tag: [t.link, t.url], color: 'var(--color-accent-slate)', textDecoration: 'underline' },
  { tag: [t.quote, t.list], color: 'var(--color-text-secondary)' },
  { tag: [t.keyword, t.controlKeyword, t.operatorKeyword], color: 'var(--color-accent-copper)' },
  { tag: [t.string, t.special(t.string)], color: 'var(--color-accent-sage)' },
  { tag: [t.number, t.bool, t.null, t.atom], color: 'var(--color-warning)' },
  {
    tag: [t.comment, t.lineComment, t.blockComment],
    color: 'var(--color-text-muted)',
    fontStyle: 'italic',
  },
  { tag: [t.typeName, t.className, t.namespace], color: 'var(--color-accent-slate)' },
  { tag: [t.propertyName, t.attributeName], color: 'var(--color-text-secondary)' },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName)],
    color: 'var(--color-accent-slate)',
  },
  { tag: t.tagName, color: 'var(--color-accent-copper)' },
  { tag: t.meta, color: 'var(--color-text-muted)' },
]);

export interface CodeMirrorEditorHandle {
  getView(): EditorView | null;
  focus(): void;
}

export interface EditorSelectionSnapshot {
  anchor: number;
  head: number;
  scrollTop: number;
}

export interface CodeMirrorEditorProps {
  value: string;
  onChange?: (value: string) => void;
  onSave?: () => void;
  onSelectionChange?: (selection: EditorSelectionSnapshot) => void;
  onViewReady?: (view: EditorView | null) => void;
  /** Selection/scroll restored from the document store on remount after mode switches. */
  initialSelection?: EditorSelectionSnapshot;
  readOnly?: boolean;
  autoFocus?: boolean;
  placeholderText?: string;
  ariaLabel?: string;
  projectId?: string | null;
  docPath?: string | null;
  onOpenWikilink?: (target: string, isEmbed: boolean) => void;
}

function collectClipboardFiles(data: DataTransfer | null): File[] {
  if (!data) return [];
  const out: File[] = [];
  if (data.files && data.files.length > 0) {
    for (let i = 0; i < data.files.length; i += 1) {
      const file = data.files.item(i);
      if (file) out.push(file);
    }
    return out;
  }
  if (data.items) {
    for (let i = 0; i < data.items.length; i += 1) {
      const item = data.items[i];
      if (item && item.kind === 'file') {
        const file = item.getAsFile();
        if (file) out.push(file);
      }
    }
  }
  return out;
}

export const CodeMirrorEditor = forwardRef<CodeMirrorEditorHandle, CodeMirrorEditorProps>(
  function CodeMirrorEditor(
    {
      value,
      onChange,
      onSave,
      onSelectionChange,
      onViewReady,
      initialSelection,
      readOnly = false,
      autoFocus = false,
      placeholderText,
      ariaLabel = 'Markdown editor',
      projectId = null,
      docPath = null,
      onOpenWikilink,
    },
    ref,
  ) {
    const containerRef = useRef<HTMLDivElement | null>(null);
    const viewRef = useRef<EditorView | null>(null);
    const valueRef = useRef(value);
    const onChangeRef = useRef(onChange);
    const onSaveRef = useRef(onSave);
    const onSelectionChangeRef = useRef(onSelectionChange);
    const onViewReadyRef = useRef(onViewReady);
    const initialSelectionRef = useRef(initialSelection);
    const projectIdRef = useRef(projectId);
    const docPathRef = useRef(docPath);
    const onOpenWikilinkRef = useRef(onOpenWikilink);
    const [mediaError, setMediaError] = useState<string | null>(null);
    const { t } = useI18n();
    const reading = usePreferencesStore((s) => s.settings.reading);
    const noteZoom = usePreferencesStore((s) => s.settings.noteZoom ?? 1);
    const frontmatterParseError = useDocumentStore((s) => s.metadata.parseError ?? null);

    valueRef.current = value;
    onChangeRef.current = onChange;
    onSaveRef.current = onSave;
    onSelectionChangeRef.current = onSelectionChange;
    onViewReadyRef.current = onViewReady;
    projectIdRef.current = projectId;
    docPathRef.current = docPath;
    onOpenWikilinkRef.current = onOpenWikilink;

    useImperativeHandle(
      ref,
      () => ({
        getView: () => viewRef.current,
        focus: () => viewRef.current?.focus(),
      }),
      [],
    );

    useEffect(() => {
      const container = containerRef.current;
      if (!container) return;

      const insertMediaFiles = (files: File[], view: EditorView) => {
        const activeProjectId = projectIdRef.current;
        const activeDocPath = docPathRef.current;
        if (!activeProjectId || !activeDocPath || files.length === 0) return;
        void (async () => {
          for (const file of files) {
            try {
              const input = await fileToMediaInput(file);
              await importAndInsertMedia(
                view,
                activeProjectId,
                activeDocPath,
                [input],
                (message) => setMediaError(message),
                () => setMediaError(null),
              );
            } catch {
              setMediaError(t('editor.couldNotImport', { name: file.name || 'file' }));
            }
          }
        })();
      };

      const extensions: Extension[] = [
        lineNumbers(),
        highlightActiveLine(),
        highlightSpecialChars(),
        drawSelection(),
        dropCursor(),
        history(),
        indentOnInput(),
        bracketMatching(),
        closeBrackets(),
        autocompletion({
          override: [
            createWikilinkCompletionSource({
              getProjectId: () => projectIdRef.current,
            }),
          ],
        }),
        highlightSelectionMatches(),
        EditorView.domEventHandlers({
          paste(event, view) {
            const files = collectClipboardFiles(event.clipboardData);
            if (files.length === 0) return false;
            if (!projectIdRef.current || !docPathRef.current) return false;
            event.preventDefault();
            insertMediaFiles(files, view);
            return true;
          },
          drop(event, view) {
            const files = collectClipboardFiles(event.dataTransfer);
            if (files.length === 0) return false;
            if (!projectIdRef.current || !docPathRef.current) return false;
            event.preventDefault();
            insertMediaFiles(files, view);
            return true;
          },
          dragover(event) {
            const types = Array.from(event.dataTransfer?.types ?? []);
            if (types.includes('Files')) {
              event.preventDefault();
              return true;
            }
            return false;
          },
          mousedown(event, view) {
            if (!(event.metaKey || event.ctrlKey) || event.button !== 0) return false;
            const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
            if (pos === null) return false;
            const line = view.state.doc.lineAt(pos);
            const col = pos - line.from;
            const pattern = /!?\[\[([^\[\]|\n]+)(?:\|[^\]\n]*)?\]\]/g;
            let match: RegExpExecArray | null = pattern.exec(line.text);
            while (match !== null) {
              const start = match.index;
              const end = start + match[0].length;
              if (col >= start && col <= end) {
                event.preventDefault();
                onOpenWikilinkRef.current?.((match[1] ?? '').trim(), match[0].startsWith('!'));
                return true;
              }
              match = pattern.exec(line.text);
            }
            return false;
          },
        }),
        EditorView.lineWrapping,
        markdown({ base: markdownLanguage, codeLanguages: languages }),
        syntaxHighlighting(inkCopperHighlight),
        mathHighlightPlugin,
        livePreviewExtension({
          getProjectId: () => projectIdRef.current,
          getDocPath: () => docPathRef.current,
          getFrontmatterError: () => useDocumentStore.getState().metadata.parseError != null,
        }),
        inkCopperTheme,
        EditorState.readOnly.of(readOnly),
        EditorView.contentAttributes.of({ 'aria-label': ariaLabel }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            onChangeRef.current?.(update.state.doc.toString());
          }
          if (update.selectionSet || update.docChanged) {
            const main = update.state.selection.main;
            onSelectionChangeRef.current?.({
              anchor: main.anchor,
              head: main.head,
              scrollTop: update.view.scrollDOM.scrollTop,
            });
          }
        }),
        Prec.high(
          keymap.of([
            {
              key: 'Mod-s',
              run: () => {
                onSaveRef.current?.();
                return true;
              },
            },
            { key: 'Mod-b', run: toggleBold },
            { key: 'Mod-i', run: toggleItalic },
            { key: 'Mod-`', run: toggleInlineCode },
            { key: 'Mod-Shift-k', run: insertLink },
            { key: 'Mod-Shift-m', run: insertMathBlock },
          ]),
        ),
        keymap.of([
          ...closeBracketsKeymap,
          ...defaultKeymap,
          ...searchKeymap,
          ...historyKeymap,
          ...completionKeymap,
          indentWithTab,
        ]),
      ];
      if (placeholderText) extensions.push(cmPlaceholder(placeholderText));

      const initial = initialSelectionRef.current;
      const docLength = valueRef.current.length;
      const initialAnchor = Math.min(Math.max(0, initial?.anchor ?? 0), docLength);
      const initialHead = Math.min(Math.max(0, initial?.head ?? 0), docLength);
      const view = new EditorView({
        state: EditorState.create({
          doc: valueRef.current,
          selection: EditorSelection.single(initialAnchor, initialHead),
          extensions,
        }),
        parent: container,
      });
      if (initial?.scrollTop) view.scrollDOM.scrollTop = initial.scrollTop;
      viewRef.current = view;

      const handleScroll = () => {
        const main = view.state.selection.main;
        onSelectionChangeRef.current?.({
          anchor: main.anchor,
          head: main.head,
          scrollTop: view.scrollDOM.scrollTop,
        });
      };
      view.scrollDOM.addEventListener('scroll', handleScroll, { passive: true });
      onViewReadyRef.current?.(view);
      if (autoFocus) view.focus();

      return () => {
        view.scrollDOM.removeEventListener('scroll', handleScroll);
        onViewReadyRef.current?.(null);
        viewRef.current = null;
        view.destroy();
      };
      // Editor is created once per mount; prop updates are handled by refs/effects below.
      // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    // Rebuild Live Preview widgets when reading preferences or frontmatter
    // parse-error state change.
    useEffect(() => {
      const view = viewRef.current;
      if (!view) return;
      view.dispatch({ effects: refreshLivePreview.of(null) });
    }, [reading, noteZoom, frontmatterParseError]);

    // Native Tauri drag-and-drop delivers filesystem paths via an event.
    useEffect(() => {
      if (!isTauriRuntime()) return;
      let disposed = false;
      let unlisten: (() => void) | undefined;
      void import('@tauri-apps/api/event')
        .then(({ listen }) =>
          listen<{ paths?: string[] }>('tauri://drag-drop', (event) => {
            const paths = event.payload?.paths;
            const view = viewRef.current;
            const projectId = projectIdRef.current;
            const docPath = docPathRef.current;
            if (!paths || paths.length === 0 || !view || !projectId || !docPath) return;
            const inputs = paths.map((sourceFilePath) => ({
              sourceFilePath,
              fileName: baseName(sourceFilePath.replace(/\\/g, '/')),
            }));
            void importAndInsertMedia(
              view,
              projectId,
              docPath,
              inputs,
              (message) => setMediaError(message),
              () => setMediaError(null),
            );
          }),
        )
        .then((stop) => {
          if (disposed) stop();
          else unlisten = stop;
        })
        .catch(() => undefined);
      return () => {
        disposed = true;
        unlisten?.();
      };
    }, []);

    // Synchronize external value changes (e.g. frontmatter patch) without
    // disturbing the cursor when the change originated from typing here.
    useEffect(() => {
      const view = viewRef.current;
      if (!view) return;
      const current = view.state.doc.toString();
      if (current === value) return;
      const main = view.state.selection.main;
      const anchor = Math.min(main.anchor, value.length);
      const head = Math.min(main.head, value.length);
      view.dispatch({
        changes: { from: 0, to: current.length, insert: value },
        selection: EditorSelection.single(anchor, head),
      });
    }, [value]);

    return (
      <div className="papyrion-editor-wrap">
        <div ref={containerRef} className="papyrion-editor-host" />
        {mediaError ? (
          <div className="papyrion-editor__media-error" role="alert">
            <span>{mediaError}</span>
            <button type="button" onClick={() => setMediaError(null)}>
              {t('editor.dismiss')}
            </button>
          </div>
        ) : null}
      </div>
    );
  },
);

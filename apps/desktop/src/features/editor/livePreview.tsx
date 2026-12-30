import { createElement } from 'react';
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { EditorSelection, StateEffect, StateField } from '@codemirror/state';
import type { EditorState, Extension } from '@codemirror/state';
import { Decoration, EditorView, WidgetType } from '@codemirror/view';
import type { DecorationSet } from '@codemirror/view';
import { usePreferencesStore } from '../../stores/usePreferencesStore';
import { readingPreferencesToCssVars } from '../../lib/readingPreferences';
import { renderMarkdownToHtml } from '../../lib/markdownRender';
import { hydrateMarkdownMedia } from '../../lib/hydrateMarkdownMedia';
import {
  extensionOf,
  resolveProjectPath,
  stripQueryAndHash,
} from '../../lib/pathUtils';
import { MediaRenderer } from '../reader/MediaRenderer';
import { EmbeddedBoardCard } from '../whiteboard/EmbeddedBoardCard';
import { DocumentPropertiesHeader } from '../properties/DocumentPropertiesHeader';
import { tGlobal } from '../../i18n/useI18n';

// ---------------------------------------------------------------------------
// Block scanning (pure, exported for tests)
// ---------------------------------------------------------------------------

export type LiveBlockKind =
  | 'frontmatter'
  | 'heading'
  | 'code'
  | 'math'
  | 'table'
  | 'media'
  | 'board'
  | 'list'
  | 'blockquote'
  | 'hr'
  | 'paragraph';

export interface ParsedStandaloneMedia {
  src: string;
  alt: string;
  title?: string;
  rootRelative: boolean;
  isBoard: boolean;
  boardPath?: string;
}

export interface LiveBlock {
  kind: LiveBlockKind;
  from: number;
  to: number;
  source: string;
  media?: ParsedStandaloneMedia;
}

interface DocLine {
  text: string;
  from: number;
  to: number;
}

function splitLines(text: string): DocLine[] {
  const lines: DocLine[] = [];
  let offset = 0;
  for (const part of text.split('\n')) {
    const start = offset;
    lines.push({ text: part, from: start, to: start + part.length });
    offset = start + part.length + 1;
  }
  return lines;
}

function isBlank(text: string): boolean {
  return text.trim().length === 0;
}

function matchFence(text: string): string | null {
  const match = text.match(/^\s{0,3}(`{3,}|~{3,})/);
  return match?.[1] ?? null;
}

function isFenceClosing(text: string, fence: string): boolean {
  const char = fence[0] === '~' ? '~' : '`';
  return new RegExp(`^\\s{0,3}${char}{3,}\\s*$`).test(text);
}

function isTableDelimiter(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed.includes('-')) return false;
  return /^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?$/.test(trimmed);
}

function isHorizontalRule(text: string): boolean {
  return /^\s{0,3}((-\s*){3,}|(\*\s*){3,}|(_\s*){3,})$/.test(text);
}

function isListStart(text: string): boolean {
  return /^\s*([-*+]|\d+[.)])\s+/.test(text);
}

function parseStandaloneMedia(text: string): ParsedStandaloneMedia | null {
  const trimmed = text.trim();
  if (!trimmed.startsWith('!')) return null;

  const wiki = trimmed.match(/^!\[\[([^\]|]+?)(?:\|([^\]]+))?\]\]$/);
  if (wiki) {
    const target = (wiki[1] ?? '').trim();
    if (!target) return null;
    const isBoard = extensionOf(stripQueryAndHash(target)) === 'excalidraw';
    return {
      src: target,
      alt: (wiki[2] ?? '').trim(),
      rootRelative: true,
      isBoard,
      boardPath: isBoard ? target : undefined,
    };
  }

  const mdImage = trimmed.match(/^!\[([^\]]*)\]\(([^)\s]+)(?:\s+["'][^"']*["'])?\)$/);
  if (mdImage) {
    const src = (mdImage[2] ?? '').trim();
    if (!src) return null;
    const isBoard = extensionOf(stripQueryAndHash(src)) === 'excalidraw';
    return {
      src,
      alt: mdImage[1] ?? '',
      rootRelative: false,
      isBoard,
      boardPath: isBoard ? src : undefined,
    };
  }

  return null;
}

function startsNewBlock(lines: DocLine[], index: number): boolean {
  const line = lines[index];
  if (!line) return false;
  const text = line.text;
  if (isBlank(text)) return true;
  if (matchFence(text)) return true;
  if (text.trimStart().startsWith('$$')) return true;
  if (/^#{1,6}\s+/.test(text)) return true;
  if (isHorizontalRule(text)) return true;
  if (/^\s*>/.test(text)) return true;
  if (isListStart(text)) return true;
  if (parseStandaloneMedia(text)) return true;
  const next = lines[index + 1];
  if (next && text.includes('|') && isTableDelimiter(next.text)) return true;
  return false;
}

/**
 * Splits a Markdown document into top-level blocks with exact source offsets.
 * Used by the Live Preview CodeMirror decorations to render inactive blocks
 * while keeping the active block's raw Markdown editable.
 */
export function parseMarkdownBlocks(text: string): LiveBlock[] {
  const lines = splitLines(text);
  const blocks: LiveBlock[] = [];

  const push = (
    kind: LiveBlockKind,
    startLine: number,
    endLine: number,
    media?: ParsedStandaloneMedia,
  ) => {
    const start = lines[startLine];
    const end = lines[endLine];
    if (!start || !end) return;
    blocks.push({
      kind,
      from: start.from,
      to: end.to,
      source: text.slice(start.from, end.to),
      media,
    });
  };

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line) break;
    if (isBlank(line.text)) {
      i += 1;
      continue;
    }

    // YAML frontmatter only at the very start of the document.
    if (i === 0 && line.text.trim() === '---') {
      let close = -1;
      for (let j = 1; j < lines.length; j += 1) {
        const candidate = lines[j];
        if (!candidate) break;
        const trimmed = candidate.text.trim();
        if (trimmed === '---' || trimmed === '...') {
          close = j;
          break;
        }
      }
      if (close > 0) {
        push('frontmatter', 0, close);
        i = close + 1;
        continue;
      }
    }

    const fence = matchFence(line.text);
    if (fence) {
      let j = i + 1;
      while (j < lines.length) {
        const candidate = lines[j];
        if (!candidate) break;
        if (isFenceClosing(candidate.text, fence)) break;
        j += 1;
      }
      const end = Math.min(j, lines.length - 1);
      push('code', i, end);
      i = end + 1;
      continue;
    }

    const trimmed = line.text.trim();
    if (trimmed.startsWith('$$')) {
      let j = i;
      if (!(trimmed.length > 2 && trimmed.endsWith('$$'))) {
        j = i + 1;
        while (j < lines.length) {
          const candidate = lines[j];
          if (!candidate) break;
          if (candidate.text.includes('$$')) break;
          j += 1;
        }
        if (j >= lines.length) j = lines.length - 1;
      }
      push('math', i, j);
      i = j + 1;
      continue;
    }

    const nextLine = lines[i + 1];
    if (line.text.includes('|') && nextLine && isTableDelimiter(nextLine.text)) {
      let j = i + 2;
      while (j < lines.length) {
        const candidate = lines[j];
        if (!candidate || isBlank(candidate.text) || !candidate.text.includes('|')) break;
        j += 1;
      }
      const end = Math.max(i + 1, j - 1);
      push('table', i, end);
      i = end + 1;
      continue;
    }

    const media = parseStandaloneMedia(line.text);
    if (media) {
      push(media.isBoard ? 'board' : 'media', i, i, media);
      i += 1;
      continue;
    }

    if (isHorizontalRule(line.text)) {
      push('hr', i, i);
      i += 1;
      continue;
    }

    if (/^#{1,6}\s+/.test(line.text)) {
      push('heading', i, i);
      i += 1;
      continue;
    }

    if (/^\s*>/.test(line.text)) {
      let j = i + 1;
      while (j < lines.length) {
        const candidate = lines[j];
        if (!candidate || !/^\s*>/.test(candidate.text)) break;
        j += 1;
      }
      const end = j - 1;
      push('blockquote', i, end);
      i = end + 1;
      continue;
    }

    if (isListStart(line.text)) {
      let j = i + 1;
      while (j < lines.length) {
        const candidate = lines[j];
        if (!candidate || isBlank(candidate.text)) break;
        if (isListStart(candidate.text) || /^\s{2,}/.test(candidate.text)) {
          j += 1;
          continue;
        }
        break;
      }
      const end = j - 1;
      push('list', i, end);
      i = end + 1;
      continue;
    }

    let j = i + 1;
    while (j < lines.length && !startsNewBlock(lines, j)) {
      j += 1;
    }
    const end = Math.max(i, j - 1);
    push('paragraph', i, end);
    i = end + 1;
  }

  return blocks;
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

export const refreshLivePreview = StateEffect.define<null>();

const blockHtmlCache = new Map<string, string>();
const blockHtmlPending = new Map<string, Promise<string>>();

/** Clears the rendered block cache (used by tests). */
export function clearLivePreviewCache(): void {
  blockHtmlCache.clear();
  blockHtmlPending.clear();
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function renderBlockHtml(source: string): Promise<string> {
  const cached = blockHtmlCache.get(source);
  if (cached !== undefined) return Promise.resolve(cached);
  const pending = blockHtmlPending.get(source);
  if (pending) return pending;
  const promise = renderMarkdownToHtml(source)
    .then((html) => {
      if (blockHtmlCache.size > 400) blockHtmlCache.clear();
      blockHtmlCache.set(source, html);
      blockHtmlPending.delete(source);
      return html;
    })
    .catch(() => {
      blockHtmlPending.delete(source);
      return `<p>${escapeHtml(source)}</p>`;
    });
  blockHtmlPending.set(source, promise);
  return promise;
}

interface WidgetContext {
  projectId: string | null;
  docPath: string | null;
  key: string;
}

function currentWidgetContext(projectId: string | null, docPath: string | null): WidgetContext {
  const settings = usePreferencesStore.getState().settings;
  const reading = settings.reading;
  return {
    projectId,
    docPath,
    key: [
      projectId ?? '',
      docPath ?? '',
      String(settings.noteZoom ?? 1),
      reading.fontFamily,
      reading.fontSizePx,
      reading.contentWidthPx,
      reading.lineHeight,
      reading.paragraphSpacingEm,
      reading.codeTheme,
      reading.codeFontSizePx,
    ].join('|'),
  };
}

function applyReadingStyle(scope: HTMLElement): void {
  const settings = usePreferencesStore.getState().settings;
  const reading = settings.reading;
  const vars = readingPreferencesToCssVars(reading, settings.noteZoom ?? 1);
  for (const [key, value] of Object.entries(vars)) {
    scope.style.setProperty(key, value);
  }
  scope.dataset.codeTheme = reading.codeTheme;
}

interface DomLifecycle {
  destroyed: boolean;
  cleanupRoot?: () => void;
  cleanupHydration?: () => void;
}

const domLifecycle = new WeakMap<HTMLElement, DomLifecycle>();

function getLifecycle(dom: HTMLElement): DomLifecycle {
  let state = domLifecycle.get(dom);
  if (!state) {
    state = { destroyed: false };
    domLifecycle.set(dom, state);
  }
  return state;
}

function destroyLifecycle(dom: HTMLElement): void {
  const state = domLifecycle.get(dom);
  if (!state) return;
  state.destroyed = true;
  try {
    state.cleanupHydration?.();
  } catch {
    // ignore
  }
  try {
    state.cleanupRoot?.();
  } catch {
    // ignore
  }
  domLifecycle.delete(dom);
}

function mountReact(host: HTMLElement, element: ReactNode, lifecycle: DomLifecycle): void {
  const root = createRoot(host);
  lifecycle.cleanupRoot = () => {
    queueMicrotask(() => {
      try {
        root.unmount();
      } catch {
        // ignore already-unmounted roots
      }
    });
  };
  root.render(element);
}

function enterBlockEdit(view: EditorView, pos: number): void {
  const cursor = Math.min(Math.max(0, pos), view.state.doc.length);
  view.dispatch({
    selection: EditorSelection.cursor(cursor),
    scrollIntoView: true,
  });
  view.focus();
}

// ---------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------

class FrontmatterWidget extends WidgetType {
  constructor(private readonly ctx: WidgetContext) {
    super();
  }

  override eq(other: WidgetType): boolean {
    return other instanceof FrontmatterWidget;
  }

  override toDOM(view: EditorView): HTMLElement {
    const outer = document.createElement('div');
    outer.className = 'cm-livepreview-block cm-livepreview-frontmatter';
    outer.dataset.liveBlock = 'frontmatter';
    const lifecycle = getLifecycle(outer);
    mountReact(
      outer,
      createElement(DocumentPropertiesHeader, {
        force: true,
        onEditYaml: () => enterBlockEdit(view, 0),
      }),
      lifecycle,
    );
    return outer;
  }

  override destroy(dom: HTMLElement): void {
    destroyLifecycle(dom);
  }
}

class MarkdownBlockWidget extends WidgetType {
  constructor(
    private readonly block: LiveBlock,
    private readonly ctx: WidgetContext,
  ) {
    super();
  }

  override eq(other: WidgetType): boolean {
    return (
      other instanceof MarkdownBlockWidget &&
      other.block.kind === this.block.kind &&
      other.block.source === this.block.source &&
      other.ctx.key === this.ctx.key
    );
  }

  override toDOM(view: EditorView): HTMLElement {
    const outer = document.createElement('div');
    outer.className = 'cm-livepreview-block';
    outer.dataset.liveBlock = this.block.kind;
    const scope = document.createElement('div');
    scope.className = 'papyrion-reader-scope cm-livepreview-scope';
    applyReadingStyle(scope);
    const content = document.createElement('div');
    content.className = 'papyrion-reader-content cm-livepreview-content';
    scope.appendChild(content);
    outer.appendChild(scope);

    const lifecycle = getLifecycle(outer);
    const { projectId, docPath } = this.ctx;

    const applyHtml = (html: string) => {
      lifecycle.cleanupHydration?.();
      content.innerHTML = html;
      lifecycle.cleanupHydration = hydrateMarkdownMedia(content, { projectId, docPath });
    };

    const cached = blockHtmlCache.get(this.block.source);
    if (cached !== undefined) {
      applyHtml(cached);
    } else {
      content.innerHTML = `<div class="cm-livepreview-pending">${escapeHtml(this.block.source)}</div>`;
      void renderBlockHtml(this.block.source).then((html) => {
        if (lifecycle.destroyed || !outer.isConnected) return;
        applyHtml(html);
      });
    }

    const handleMouseDown = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest('button,input,select,textarea,a,.papyrion-lightbox,.papyrion-media__img')) {
        return;
      }
      event.preventDefault();
      enterBlockEdit(view, this.block.from);
    };
    outer.addEventListener('mousedown', handleMouseDown);
    lifecycle.cleanupRoot = () => outer.removeEventListener('mousedown', handleMouseDown);

    return outer;
  }

  override destroy(dom: HTMLElement): void {
    destroyLifecycle(dom);
  }
}

class MediaBlockWidget extends WidgetType {
  constructor(
    private readonly block: LiveBlock,
    private readonly ctx: WidgetContext,
  ) {
    super();
  }

  override eq(other: WidgetType): boolean {
    return (
      other instanceof MediaBlockWidget &&
      other.block.kind === this.block.kind &&
      other.block.source === this.block.source &&
      other.ctx.key === this.ctx.key
    );
  }

  override toDOM(view: EditorView): HTMLElement {
    const outer = document.createElement('div');
    outer.className = 'cm-livepreview-block cm-livepreview-media';
    outer.dataset.liveBlock = this.block.kind;
    const scope = document.createElement('div');
    scope.className = 'papyrion-reader-scope cm-livepreview-scope';
    applyReadingStyle(scope);
    const content = document.createElement('div');
    content.className = 'papyrion-reader-content cm-livepreview-content';
    scope.appendChild(content);
    outer.appendChild(scope);

    const host = document.createElement('div');
    host.className = 'cm-livepreview-media__host';
    content.appendChild(host);

    const lifecycle = getLifecycle(outer);
    const media = this.block.media;
    if (media) {
      if (media.isBoard) {
        const resolved =
          resolveProjectPath(this.ctx.docPath, media.boardPath ?? media.src, {
            rootRelative: media.rootRelative,
          }) ?? media.src;
        mountReact(
          host,
          createElement(EmbeddedBoardCard, {
            projectId: this.ctx.projectId ?? '',
            boardPath: resolved,
          }),
          lifecycle,
        );
      } else {
        mountReact(
          host,
          createElement(MediaRenderer, {
            src: media.src,
            alt: media.alt,
            title: media.title,
            kind: 'auto' as const,
            projectId: this.ctx.projectId,
            docPath: this.ctx.docPath,
            rootRelative: media.rootRelative,
          }),
          lifecycle,
        );
      }
    }

    const editBtn = document.createElement('button');
    editBtn.type = 'button';
    editBtn.className = 'cm-livepreview-edit-btn';
    editBtn.title = tGlobal('editor.editSourceTitle');
    editBtn.textContent = tGlobal('editor.editSource');
    editBtn.addEventListener('click', (event) => {
      event.preventDefault();
      event.stopPropagation();
      enterBlockEdit(view, this.block.from);
    });
    outer.appendChild(editBtn);

    const handleDoubleClick = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest('button,input,a,.papyrion-lightbox')) return;
      event.preventDefault();
      enterBlockEdit(view, this.block.from);
    };
    outer.addEventListener('dblclick', handleDoubleClick);

    lifecycle.cleanupRoot = () => {
      outer.removeEventListener('dblclick', handleDoubleClick);
    };

    return outer;
  }

  override destroy(dom: HTMLElement): void {
    destroyLifecycle(dom);
  }
}

// ---------------------------------------------------------------------------
// Decorations + ViewPlugin
// ---------------------------------------------------------------------------

export interface LivePreviewOptions {
  getProjectId: () => string | null;
  getDocPath: () => string | null;
  getFrontmatterError: () => boolean;
}

function rangeIntersectsSelection(
  state: EditorState,
  from: number,
  to: number,
): boolean {
  return state.selection.ranges.some((range) => range.from <= to && range.to >= from);
}

function buildDecorations(
  state: EditorState,
  blocks: LiveBlock[],
  options: LivePreviewOptions,
): DecorationSet {
  const ctx = currentWidgetContext(options.getProjectId(), options.getDocPath());
  const frontmatterError = options.getFrontmatterError();
  const ranges: Array<{ from: number; to: number; deco: Decoration }> = [];

  for (const block of blocks) {
    const active = rangeIntersectsSelection(state, block.from, block.to);
    if (block.kind === 'frontmatter') {
      if (frontmatterError || active) continue;
      ranges.push({
        from: block.from,
        to: block.to,
        deco: Decoration.replace({
          widget: new FrontmatterWidget(ctx),
          block: true,
        }),
      });
      continue;
    }
    if (active) continue;
    const widget =
      block.kind === 'media' || block.kind === 'board'
        ? new MediaBlockWidget(block, ctx)
        : new MarkdownBlockWidget(block, ctx);
    ranges.push({
      from: block.from,
      to: block.to,
      deco: Decoration.replace({ widget, block: true }),
    });
  }

  return Decoration.set(
    ranges.map((entry) => entry.deco.range(entry.from, entry.to)),
    true,
  );
}

interface LivePreviewState {
  blocks: LiveBlock[];
  decorations: DecorationSet;
}

/**
 * CodeMirror 6 Live Preview extension: blocks not intersecting the current
 * selection are rendered as rich Markdown/HTML/media widgets (Obsidian-style
 * Live Preview); clicking a rendered block enters raw Markdown editing.
 *
 * Block decorations must be provided by a `StateField` (CodeMirror forbids
 * block widgets from view plugins).
 */
export function livePreviewExtension(options: LivePreviewOptions): Extension {
  return StateField.define<LivePreviewState>({
    create(state) {
      const blocks = parseMarkdownBlocks(state.doc.toString());
      return { blocks, decorations: buildDecorations(state, blocks, options) };
    },
    update(value, transaction) {
      const refresh = transaction.effects.some((effect) => effect.is(refreshLivePreview));
      const docChanged = transaction.docChanged;
      const selectionChanged = !transaction.startState.selection.eq(transaction.state.selection);
      if (!docChanged && !refresh && !selectionChanged) {
        return value;
      }
      const blocks =
        docChanged || refresh ? parseMarkdownBlocks(transaction.state.doc.toString()) : value.blocks;
      return {
        blocks,
        decorations: buildDecorations(transaction.state, blocks, options),
      };
    },
    provide: (field) =>
      EditorView.decorations.from(field, (value) => value.decorations),
  });
}

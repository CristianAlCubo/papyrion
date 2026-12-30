import { unified } from 'unified';
import type { Plugin } from 'unified';
import remarkParse from 'remark-parse';
import remarkGfm from 'remark-gfm';
import remarkMath from 'remark-math';
import remarkRehype from 'remark-rehype';
import rehypeKatex from 'rehype-katex';
import rehypeSanitize, { defaultSchema } from 'rehype-sanitize';
import rehypeStringify from 'rehype-stringify';
import { createHighlighter } from 'shiki';
import type { BundledLanguage, Highlighter } from 'shiki';
import { detectMediaKind, extensionOf, stripQueryAndHash } from './pathUtils';

interface HastText {
  type: 'text';
  value: string;
}

interface HastElement {
  type: 'element';
  tagName: string;
  properties: Record<string, unknown>;
  children: HastNode[];
}

interface HastRoot {
  type: 'root';
  children: HastNode[];
}

interface HastOther {
  type: string;
  children?: HastNode[];
  value?: string;
}

type HastNode = HastText | HastElement | HastOther;

function isElement(node: HastNode): node is HastElement {
  return node.type === 'element' && typeof (node as HastElement).tagName === 'string';
}

function isText(node: HastNode): node is HastText {
  return node.type === 'text' && typeof (node as HastText).value === 'string';
}

// ---------------------------------------------------------------------------
// Wikilinks [[Target|Alias]] and whiteboard embeds ![[path.excalidraw]]
// ---------------------------------------------------------------------------

function splitWikilinksAndEmbeds(text: string): HastNode[] {
  const pattern = /!?\[\[([^\]|]+?)(?:\|([^\]]+))?\]\]/g;
  const result: HastNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null = pattern.exec(text);
  while (match !== null) {
    if (match.index > lastIndex) {
      result.push({ type: 'text', value: text.slice(lastIndex, match.index) });
    }
    const token = match[0];
    const rawTarget = (match[1] ?? '').trim();
    const rawAlias = match[2]?.trim();
    lastIndex = match.index + token.length;

    if (rawTarget.length === 0) {
      result.push({ type: 'text', value: token });
    } else if (token.startsWith('!')) {
      if (extensionOf(stripQueryAndHash(rawTarget)) === 'excalidraw') {
        result.push({
          type: 'element',
          tagName: 'div',
          properties: {
            className: ['papyrion-board-embed'],
            dataBoardPath: rawTarget,
            dataBoardRootRelative: 'true',
          },
          children: [],
        });
      } else {
        result.push({
          type: 'element',
          tagName: 'div',
          properties: {
            className: ['papyrion-media-slot'],
            dataMediaKind: detectMediaKind(rawTarget),
            dataMediaSrc: rawTarget,
            dataMediaAlt: rawAlias ?? '',
            dataMediaRootRelative: 'true',
          },
          children: [],
        });
      }
    } else {
      result.push({
        type: 'element',
        tagName: 'a',
        properties: {
          className: ['papyrion-wikilink'],
          dataTarget: rawTarget,
          href: '#',
        },
        children: [{ type: 'text', value: rawAlias && rawAlias.length > 0 ? rawAlias : rawTarget }],
      });
    }
    match = pattern.exec(text);
  }
  if (lastIndex < text.length) {
    result.push({ type: 'text', value: text.slice(lastIndex) });
  }
  return result;
}

function transformChildren(parent: HastElement | HastRoot): void {
  const next: HastNode[] = [];
  for (const child of parent.children) {
    if (isElement(child)) {
      if (child.tagName === 'pre' || child.tagName === 'code' || child.tagName === 'script' || child.tagName === 'style') {
        next.push(child);
        continue;
      }
      const transformed = transformElement(child);
      next.push(transformed);
    } else if (isText(child) && child.value.includes('[[')) {
      next.push(...splitWikilinksAndEmbeds(child.value));
    } else {
      next.push(child);
    }
  }
  // A paragraph containing only an embed becomes the embed block itself.
  if (parent.type === 'root') {
    parent.children = flattenStandaloneEmbeds(next);
  } else if (isElement(parent) && parent.tagName === 'p') {
    const meaningful = next.filter((n) => !(isText(n) && n.value.trim() === ''));
    if (
      meaningful.length === 1 &&
      isElement(meaningful[0] as HastNode) &&
      (meaningful[0] as HastElement).tagName === 'div'
    ) {
      parent.children = meaningful;
    } else {
      parent.children = next;
    }
  } else {
    parent.children = next;
  }
}

function transformElement(element: HastElement): HastNode {
  if (!element.children) return element;
  transformChildren(element);
  // Promote a paragraph that only wrapped an embed div.
  if (element.tagName === 'p' && element.children.length === 1) {
    const only = element.children[0];
    if (only && isElement(only) && only.tagName === 'div') {
      return only;
    }
  }
  return element;
}

function flattenStandaloneEmbeds(nodes: HastNode[]): HastNode[] {
  const out: HastNode[] = [];
  for (const node of nodes) {
    if (isElement(node) && node.tagName === 'p') {
      const meaningful = node.children.filter(
        (n) => !(isText(n) && n.value.trim() === ''),
      );
      if (
        meaningful.length === 1 &&
        meaningful[0] &&
        isElement(meaningful[0]) &&
        meaningful[0].tagName === 'div'
      ) {
        out.push(meaningful[0]);
        continue;
      }
    }
    out.push(node);
  }
  return out;
}

const rehypeWikilinks: Plugin = (() => {
  return (tree: unknown) => {
    const root = tree as HastRoot;
    if (root.type === 'root' && Array.isArray(root.children)) {
      transformChildren(root);
    }
  };
}) as unknown as Plugin;

// ---------------------------------------------------------------------------
// Media & Excalidraw embed placeholders (hydrated by MarkdownReader)
// ---------------------------------------------------------------------------

function makeMediaSlot(
  kind: string,
  src: string,
  alt: string,
  title: string,
  rootRelative: boolean,
): HastElement {
  return {
    type: 'element',
    tagName: 'div',
    properties: {
      className: ['papyrion-media-slot'],
      dataMediaKind: kind,
      dataMediaSrc: src,
      dataMediaAlt: alt,
      dataMediaTitle: title,
      dataMediaRootRelative: rootRelative ? 'true' : 'false',
    },
    children: [],
  };
}

function isUnsafeMediaSrc(src: string): boolean {
  return /^\s*(javascript|vbscript|data\s*:\s*text\/html)/i.test(src);
}

function convertMediaElement(element: HastElement): HastNode {
  if (element.tagName === 'img') {
    const src = typeof element.properties.src === 'string' ? element.properties.src : '';
    if (!src || isUnsafeMediaSrc(src)) return element;
    if (extensionOf(stripQueryAndHash(src)) === 'excalidraw') {
      return {
        type: 'element',
        tagName: 'div',
        properties: {
          className: ['papyrion-board-embed'],
          dataBoardPath: src,
          dataBoardRootRelative: 'false',
        },
        children: [],
      };
    }
    const alt = typeof element.properties.alt === 'string' ? element.properties.alt : '';
    const title = typeof element.properties.title === 'string' ? element.properties.title : '';
    return makeMediaSlot(detectMediaKind(src), src, alt, title, false);
  }

  if (element.tagName === 'video' || element.tagName === 'audio') {
    let src = typeof element.properties.src === 'string' ? element.properties.src : '';
    if (!src) {
      const sourceChild = element.children.find(
        (child): child is HastElement => isElement(child) && child.tagName === 'source',
      );
      if (sourceChild && typeof sourceChild.properties.src === 'string') {
        src = sourceChild.properties.src;
      }
    }
    if (!src || isUnsafeMediaSrc(src)) return element;
    const title = typeof element.properties.title === 'string' ? element.properties.title : '';
    return makeMediaSlot(element.tagName, src, title, title, false);
  }

  return element;
}

function transformMediaTree(node: HastNode): HastNode {
  if (!isElement(node)) return node;
  if (node.tagName === 'pre' || node.tagName === 'code' || node.tagName === 'script' || node.tagName === 'style') {
    return node;
  }
  if (node.tagName === 'img' || node.tagName === 'video' || node.tagName === 'audio') {
    return convertMediaElement(node);
  }
  node.children = node.children.map((child) => transformMediaTree(child));
  return node;
}

const rehypeMediaEmbeds: Plugin = (() => {
  return (tree: unknown) => {
    const root = tree as HastRoot;
    if (root.type === 'root' && Array.isArray(root.children)) {
      const transformed = root.children.map((child) => transformMediaTree(child));
      root.children = flattenStandaloneEmbeds(transformed);
    }
  };
}) as unknown as Plugin;

// ---------------------------------------------------------------------------
// Shiki syntax highlighting plugin
// ---------------------------------------------------------------------------

const INITIAL_LANGS: BundledLanguage[] = [
  'javascript',
  'typescript',
  'tsx',
  'jsx',
  'json',
  'rust',
  'python',
  'bash',
  'css',
  'html',
  'markdown',
  'yaml',
];

let highlighterPromise: Promise<Highlighter> | null = null;

function getHighlighter(): Promise<Highlighter> {
  if (!highlighterPromise) {
    highlighterPromise = createHighlighter({
      themes: ['github-light', 'github-dark'],
      langs: INITIAL_LANGS,
    });
  }
  return highlighterPromise;
}

function normalizeProperties(node: HastNode): void {
  if (!isElement(node)) {
    if ('children' in node && Array.isArray(node.children)) {
      for (const child of node.children) normalizeProperties(child);
    }
    return;
  }
  const props = node.properties;
  if (typeof props.class === 'string') {
    props.className = props.class.split(/\s+/).filter(Boolean);
    delete props.class;
  } else if (Array.isArray(props.className)) {
    // already normalized
  } else if (typeof props.className === 'string') {
    props.className = (props.className as string).split(/\s+/).filter(Boolean);
  }
  for (const child of node.children) normalizeProperties(child);
}

function textContent(node: HastNode): string {
  if (isText(node)) return node.value;
  if ('children' in node && Array.isArray(node.children)) {
    return node.children.map((child) => textContent(child)).join('');
  }
  return '';
}

async function resolveLanguage(highlighter: Highlighter, raw: string): Promise<string> {
  const lang = raw.trim().toLowerCase();
  if (!lang) return 'text';
  if (lang === 'text' || lang === 'plaintext' || lang === 'txt' || lang === 'ansi') return 'text';
  try {
    const loaded = highlighter.getLoadedLanguages();
    if (!loaded.includes(lang as BundledLanguage)) {
      await highlighter.loadLanguage(lang as BundledLanguage);
    }
  } catch {
    // Might be an alias of an already-loaded language; let codeToHast resolve it.
  }
  return lang;
}

async function highlightPre(preNode: HastElement, highlighter: Highlighter): Promise<void> {
  const codeChild = preNode.children.find(
    (c): c is HastElement => isElement(c) && c.tagName === 'code',
  );
  if (!codeChild) return;
  const classes = Array.isArray(codeChild.properties.className)
    ? (codeChild.properties.className as unknown[]).map(String)
    : typeof codeChild.properties.className === 'string'
      ? (codeChild.properties.className as string).split(/\s+/)
      : [];
  const languageClass = classes.find((c) => c.startsWith('language-'));
  const rawLang = languageClass ? languageClass.slice('language-'.length) : 'text';
  const code = textContent(codeChild).replace(/\n$/, '');
  const lang = await resolveLanguage(highlighter, rawLang);

  const renderWith = (renderLang: string): HastElement | null => {
    const hast = highlighter.codeToHast(code, {
      lang: renderLang,
      themes: { light: 'github-light', dark: 'github-dark' },
      defaultColor: false,
    });
    const pre = (hast.children as unknown as HastNode[]).find(
      (n): n is HastElement => isElement(n) && n.tagName === 'pre',
    );
    return pre ?? null;
  };

  let highlighted: HastElement | null = null;
  try {
    highlighted = renderWith(lang);
  } catch {
    try {
      highlighted = renderWith('text');
    } catch {
      highlighted = null;
    }
  }

  if (highlighted) {
    normalizeProperties(highlighted);
    preNode.properties = highlighted.properties;
    preNode.children = highlighted.children;
  }
}

async function highlightNode(node: HastNode, highlighter: Highlighter): Promise<void> {
  if (!isElement(node)) return;
  if (node.tagName === 'pre') {
    await highlightPre(node, highlighter);
    return;
  }
  for (const child of node.children) {
    await highlightNode(child, highlighter);
  }
}

function createShikiPlugin(highlighter: Highlighter): Plugin {
  return (() => {
    return async (tree: unknown) => {
      const root = tree as HastRoot;
      if (root.type !== 'root' || !Array.isArray(root.children)) return;
      for (const child of root.children) {
        await highlightNode(child, highlighter);
      }
    };
  }) as unknown as Plugin;
}

// ---------------------------------------------------------------------------
// Strict sanitize schema (Markdown + GFM + KaTeX/MathML + Shiki + safe media)
// ---------------------------------------------------------------------------

const MATHML_TAGS = [
  'math',
  'semantics',
  'annotation',
  'annotation-xml',
  'mrow',
  'mi',
  'mo',
  'mn',
  'ms',
  'mtext',
  'mspace',
  'msup',
  'msub',
  'msubsup',
  'mfrac',
  'msqrt',
  'mroot',
  'mstyle',
  'mpadded',
  'mphantom',
  'menclose',
  'mfenced',
  'mtable',
  'mtr',
  'mtd',
  'munder',
  'mover',
  'munderover',
  'mglyph',
];

const MATHML_ATTRIBUTES = [
  'xmlns',
  'display',
  'mathvariant',
  'stretchy',
  'width',
  'height',
  'depth',
  'lspace',
  'rspace',
  'accent',
  'accentunder',
  'columnalign',
  'rowspacing',
  'columnspacing',
  'rowspan',
  'columnspan',
  'fence',
  'separator',
  'symmetric',
  'maxsize',
  'minsize',
  'movablelimits',
  'scriptlevel',
  'displaystyle',
  'scriptsizemultiplier',
  'linethickness',
  'notation',
  'voffset',
  'encoding',
  'ariaHidden',
  'ariaLabel',
];

const sanitizeSchema = {
  ...defaultSchema,
  tagNames: Array.from(
    new Set([
      ...(defaultSchema.tagNames ?? []),
      ...MATHML_TAGS,
      'video',
      'audio',
      'source',
      'track',
      'iframe',
      'mark',
      'figure',
      'figcaption',
    ]),
  ),
  attributes: {
    ...defaultSchema.attributes,
    '*': Array.from(
      new Set([...(defaultSchema.attributes?.['*'] ?? []), ...MATHML_ATTRIBUTES]),
    ),
    a: ['href', 'className', 'dataTarget', 'title', 'target', 'rel'],
    span: ['className', 'style', 'ariaHidden', 'ariaLabel'],
    pre: ['className', 'style', 'tabIndex'],
    code: ['className', 'style'],
    div: [
      'className',
      'dataBoardPath',
      'dataBoardRootRelative',
      'dataMediaKind',
      'dataMediaSrc',
      'dataMediaAlt',
      'dataMediaTitle',
      'dataMediaRootRelative',
      'style',
    ],
    p: ['className'],
    li: ['className'],
    ul: ['className'],
    ol: ['className'],
    input: [
      ['type', 'checkbox'],
      ['disabled', true],
      'checked',
      'className',
    ],
    img: ['src', 'alt', 'title', 'width', 'height', 'className'],
    video: ['src', 'controls', 'poster', 'preload', 'width', 'height', 'className'],
    audio: ['src', 'controls', 'preload', 'className'],
    source: ['src', 'srcSet', 'type', 'media'],
    track: ['src', 'kind', 'srcLang', 'label', 'default'],
    iframe: [
      [
        'src',
        /^https:\/\/www\.youtube-nocookie\.com\/embed\/[^"']*$/,
        /^https:\/\/player\.vimeo\.com\/video\/[^"']*$/,
      ],
      'title',
      'width',
      'height',
      'allowFullScreen',
    ],
    ...Object.fromEntries(
      MATHML_TAGS.map((tag) => [tag, ['className', 'style', ...MATHML_ATTRIBUTES]]),
    ),
  },
  protocols: {
    ...defaultSchema.protocols,
    src: [...(defaultSchema.protocols?.src ?? []), 'papyrion-asset'],
  },
};

/**
 * Renders Markdown to sanitized HTML using the unified Reader pipeline:
 * remark-parse -> remark-gfm -> remark-math -> remark-rehype -> rehype-katex
 * -> wikilink/embed transform -> Shiki highlighting -> rehype-sanitize -> HTML.
 */
const katexPlugin = rehypeKatex as unknown as Plugin<
  [options: { throwOnError: boolean; strict: string }]
>;
const sanitizePlugin = rehypeSanitize as unknown as Plugin<[schema: typeof sanitizeSchema]>;

export async function renderMarkdownToHtml(markdown: string): Promise<string> {
  const highlighter = await getHighlighter();
  const processor = unified()
    .use(remarkParse)
    .use(remarkGfm)
    .use(remarkMath)
    .use(remarkRehype)
    .use(katexPlugin, { throwOnError: false, strict: 'ignore' })
    .use(rehypeWikilinks)
    .use(rehypeMediaEmbeds)
    .use(createShikiPlugin(highlighter))
    .use(sanitizePlugin, sanitizeSchema)
    .use(rehypeStringify);

  const file = await processor.process(markdown);
  return String(file);
}

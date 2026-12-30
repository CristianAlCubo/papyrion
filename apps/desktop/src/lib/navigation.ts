import type { FileNode } from '@papyrion/shared';
import { baseName, fileStem, normalizeProjectPath, resolveProjectPath, safeDecodeUriComponent, stripQueryAndHash } from './pathUtils';

/** Flattens a file tree into a list of non-folder file nodes. */
export function flattenFileNodes(nodes: FileNode[]): FileNode[] {
  const out: FileNode[] = [];
  const walk = (list: FileNode[]) => {
    for (const node of list) {
      if (node.kind === 'folder') {
        if (node.children) walk(node.children);
      } else {
        out.push(node);
      }
    }
  };
  walk(nodes);
  return out;
}

export interface RawLinkTarget {
  target: string;
  alias?: string;
  heading?: string;
  isEmbed: boolean;
}

/** Parses a raw wikilink token such as `![[Notes/Arch.md#H|Alias]]`. */
export function parseWikilinkToken(rawText: string): RawLinkTarget {
  let text = rawText.trim();
  const isEmbed = text.startsWith('!');
  if (isEmbed) text = text.slice(1);
  if (text.startsWith('[[') && text.endsWith(']]')) text = text.slice(2, -2);
  const pipeIdx = text.indexOf('|');
  const alias = pipeIdx >= 0 ? text.slice(pipeIdx + 1).trim() : undefined;
  const withoutAlias = pipeIdx >= 0 ? text.slice(0, pipeIdx) : text;
  const hashIdx = withoutAlias.indexOf('#');
  const heading = hashIdx >= 0 ? withoutAlias.slice(hashIdx + 1) : undefined;
  const target = (hashIdx >= 0 ? withoutAlias.slice(0, hashIdx) : withoutAlias).trim();
  return { target, alias, heading, isEmbed };
}

export interface ResolvedTarget {
  /** Best project-relative path (existing file path or intended new path). */
  path: string;
  exists: boolean;
}

function hasExtension(path: string): boolean {
  const name = baseName(path);
  const idx = name.lastIndexOf('.');
  return idx > 0 && idx < name.length - 1;
}

/**
 * Resolves a wikilink/relative link target against the current project tree.
 * Existing notes match by normalized path, path stem, or basename; missing
 * targets resolve to a sensible `.md` path (under `Notes/` for bare names).
 */
export function resolveLinkTarget(
  files: FileNode[],
  docPath: string | null,
  rawTarget: string,
  options: ResolvePathOptionsLike = {},
): ResolvedTarget {
  const decoded = safeDecodeUriComponent(stripQueryAndHash(rawTarget.trim()));
  if (!decoded) return { path: '', exists: false };

  const rootRelative = options.rootRelative === true || !/^\.{1,2}\//.test(decoded);
  const baseResolved = resolveProjectPath(docPath, decoded, { rootRelative });
  const candidateBase = baseResolved ?? normalizeProjectPath(decoded.replace(/^\/+/, '')) ?? decoded;

  const lowerMap = new Map<string, string>();
  for (const file of files) lowerMap.set(file.path.toLowerCase(), file.path);

  const candidates: string[] = [];
  candidates.push(candidateBase);
  if (!hasExtension(candidateBase)) {
    candidates.push(`${candidateBase}.md`);
    candidates.push(`${candidateBase}.excalidraw`);
  }
  for (const candidate of candidates) {
    const found = lowerMap.get(candidate.toLowerCase());
    if (found) return { path: found, exists: true };
  }

  // Fallback match by basename/stem for bare wikilinks (e.g. [[Architecture]]).
  const normalizedTarget = candidateBase.toLowerCase();
  if (!normalizedTarget.includes('/')) {
    const stemMatches = files.filter(
      (file) =>
        fileStem(file.path).toLowerCase() === normalizedTarget ||
        baseName(file.path).toLowerCase() === normalizedTarget,
    );
    if (stemMatches.length > 0) {
      const preferred =
        stemMatches.find((file) => file.path.toLowerCase().startsWith('notes/')) ?? stemMatches[0];
      if (preferred) return { path: preferred.path, exists: true };
    }
  } else {
    const basenameMatches = files.filter(
      (file) => baseName(file.path).toLowerCase() === baseName(candidateBase).toLowerCase(),
    );
    if (basenameMatches.length === 1) {
      const only = basenameMatches[0];
      if (only) return { path: only.path, exists: true };
    }
  }

  // Missing target: choose the intended new note path.
  if (hasExtension(candidateBase)) {
    return { path: candidateBase, exists: false };
  }
  const rooted = options.rootRelative === true || !/^\.{1,2}\//.test(decoded);
  const missingPath =
    rooted && !decoded.includes('/') ? `Notes/${decoded}.md` : `${candidateBase}.md`;
  return { path: normalizeProjectPath(missingPath) ?? `${decoded}.md`, exists: false };
}

interface ResolvePathOptionsLike {
  rootRelative?: boolean;
}

/** Derives a clean title from a wikilink/raw target (without brackets/alias). */
export function titleFromRawLink(rawText: string): string {
  const parsed = parseWikilinkToken(rawText);
  const target = parsed.target || rawText;
  return fileStem(target) || target;
}

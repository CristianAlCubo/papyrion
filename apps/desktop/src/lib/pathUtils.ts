/** Path and URL helpers shared by media rendering, reader links and navigation. */

export function safeDecodeUriComponent(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

export function stripQueryAndHash(value: string): string {
  const hashIdx = value.indexOf('#');
  const beforeHash = hashIdx === -1 ? value : value.slice(0, hashIdx);
  const queryIdx = beforeHash.indexOf('?');
  return queryIdx === -1 ? beforeHash : beforeHash.slice(0, queryIdx);
}

export function dirOf(relPath: string | null | undefined): string {
  if (!relPath) return '';
  const idx = relPath.lastIndexOf('/');
  return idx === -1 ? '' : relPath.slice(0, idx);
}

export function baseName(relPath: string): string {
  const idx = relPath.lastIndexOf('/');
  return idx === -1 ? relPath : relPath.slice(idx + 1);
}

export function fileStem(relPath: string): string {
  const name = baseName(relPath);
  const idx = name.lastIndexOf('.');
  return idx <= 0 ? name : name.slice(0, idx);
}

export function extensionOf(relPath: string): string {
  const name = baseName(stripQueryAndHash(relPath));
  const idx = name.lastIndexOf('.');
  return idx <= 0 ? '' : name.slice(idx + 1).toLowerCase();
}

export function normalizeProjectPath(raw: string): string | null {
  const normalized = raw.replace(/\\/g, '/');
  const segments: string[] = [];
  for (const segment of normalized.split('/')) {
    if (segment === '' || segment === '.') continue;
    if (segment === '..') {
      if (segments.length === 0) return null;
      segments.pop();
      continue;
    }
    segments.push(segment);
  }
  if (segments.length === 0) return null;
  return segments.join('/');
}

export interface ResolvePathOptions {
  /** Treat the target as project-root relative (wikilinks/board embeds). */
  rootRelative?: boolean;
}

/**
 * Resolves a project-relative target from `raw` relative to the containing
 * document (or project root when `rootRelative` is set). Returns `null` when
 * the target would escape the project root.
 */
export function resolveProjectPath(
  docPath: string | null | undefined,
  raw: string,
  options: ResolvePathOptions = {},
): string | null {
  const decoded = safeDecodeUriComponent(stripQueryAndHash(raw.trim()));
  if (!decoded) return null;
  if (options.rootRelative || decoded.startsWith('/')) {
    return normalizeProjectPath(decoded.replace(/^\/+/, ''));
  }
  const dir = dirOf(docPath);
  return normalizeProjectPath(dir ? `${dir}/${decoded}` : decoded);
}

export type MediaKind = 'image' | 'video' | 'audio' | 'attachment';

export function detectMediaKind(src: string): MediaKind {
  const ext = extensionOf(src);
  if (['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'avif'].includes(ext)) return 'image';
  if (['mp4', 'webm', 'mov', 'mkv', 'avi'].includes(ext)) return 'video';
  if (['mp3', 'wav', 'ogg', 'm4a', 'flac', 'aac'].includes(ext)) return 'audio';
  return 'attachment';
}

export function isExternalUrl(src: string): boolean {
  return /^(https?:)?\/\//i.test(src.trim());
}

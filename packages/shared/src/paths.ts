// POSIX project-relative path helpers mirroring `crates/core/src/path.rs`.

/** Normalizes backslashes, collapses duplicate slashes, strips trailing slash. */
export function normalizeRelPath(raw: string): string {
  const normalized = raw.replace(/\\/g, '/');
  const segments: string[] = [];
  for (const segment of normalized.split('/')) {
    if (segment === '' || segment === '.') continue;
    if (segment === '..') {
      throw new Error(`Path traversal segment not allowed: ${raw}`);
    }
    segments.push(segment);
  }
  if (segments.length === 0) {
    throw new Error('Path must not be empty');
  }
  return segments.join('/');
}

/** Returns the parent directory of a normalized relative path ('' at root). */
export function dirname(relPath: string): string {
  const normalized = normalizeRelPath(relPath);
  const idx = normalized.lastIndexOf('/');
  return idx < 0 ? '' : normalized.slice(0, idx);
}

/** Returns the final segment of a relative path. */
export function basename(relPath: string): string {
  const normalized = normalizeRelPath(relPath);
  const idx = normalized.lastIndexOf('/');
  return idx < 0 ? normalized : normalized.slice(idx + 1);
}

/** Returns the filename without its final extension. */
export function stem(relPath: string): string {
  const name = basename(relPath);
  const idx = name.lastIndexOf('.');
  return idx <= 0 ? name : name.slice(0, idx);
}

/**
 * Computes a POSIX relative Markdown link from the source document's folder to
 * a target project-relative path, prefixed with `./` or `../` segments.
 */
export function computeRelativeMarkdownLink(sourceDocPath: string, targetRelPath: string): string {
  const sourceDir = dirname(sourceDocPath);
  const target = normalizeRelPath(targetRelPath);
  const fromParts = sourceDir === '' ? [] : sourceDir.split('/');
  const toParts = target.split('/');

  let common = 0;
  while (
    common < fromParts.length &&
    common < toParts.length - 1 &&
    fromParts[common] === toParts[common]
  ) {
    common += 1;
  }

  const up = fromParts.length - common;
  const rest = toParts.slice(common);
  const prefix = up === 0 ? './' : '../'.repeat(up);
  return prefix + rest.map(encodePathSegmentIfNeeded).join('/');
}

function encodePathSegmentIfNeeded(segment: string): string {
  // Keep spaces readable in Markdown links; only escape characters that break
  // Markdown link parsing.
  return segment.replace(/\(/g, '%28').replace(/\)/g, '%29');
}

/** Converts an absolute/relative folder path to a normalized POSIX path. */
export function joinRelPaths(...parts: string[]): string {
  const filtered = parts.filter((p) => p !== '');
  if (filtered.length === 0) return '';
  return normalizeRelPath(filtered.join('/'));
}

export function isMarkdownPath(relPath: string): boolean {
  return relPath.toLowerCase().endsWith('.md') || relPath.toLowerCase().endsWith('.markdown');
}

export function isExcalidrawPath(relPath: string): boolean {
  return relPath.toLowerCase().endsWith('.excalidraw');
}

export function isImagePath(relPath: string): boolean {
  return /\.(png|jpe?g|gif|webp|svg|bmp|avif)$/i.test(relPath);
}

export function isVideoPath(relPath: string): boolean {
  return /\.(mp4|webm|mov|mkv|avi)$/i.test(relPath);
}

export function isAudioPath(relPath: string): boolean {
  return /\.(mp3|wav|ogg|flac|m4a|aac)$/i.test(relPath);
}

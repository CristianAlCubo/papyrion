/**
 * Lightweight frontmatter-aware body extraction for live editing.
 * Mirrors `papyrion_markdown::split_frontmatter` so Reading Mode and Split View
 * can update immediately while typing without an IPC round-trip on every key.
 * Authoritative YAML parsing/round-tripping always happens in Rust.
 */
export function extractBodyContent(raw: string): string {
  const stripped = raw.startsWith('\uFEFF') ? raw.slice(1) : raw;
  let rest: string;
  if (stripped.startsWith('---\r\n')) {
    rest = stripped.slice(5);
  } else if (stripped.startsWith('---\n')) {
    rest = stripped.slice(4);
  } else {
    return stripped;
  }

  let lineStart = 0;
  while (lineStart < rest.length) {
    const nl = rest.indexOf('\n', lineStart);
    const lineEnd = nl === -1 ? rest.length : nl;
    let line = rest.slice(lineStart, lineEnd);
    if (line.endsWith('\r')) line = line.slice(0, -1);
    const trimmed = line.replace(/[ \t]+$/, '');
    if (trimmed === '---' || trimmed === '...') {
      return rest.slice(nl === -1 ? lineEnd : lineEnd + 1);
    }
    if (nl === -1) break;
    lineStart = nl + 1;
  }
  // Unclosed opening fence is treated as ordinary body content.
  return stripped;
}

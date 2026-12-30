import { diffLines } from 'diff';

export type DiffLineKind = 'equal' | 'added' | 'removed';

export interface DiffLine {
  kind: DiffLineKind;
  oldNumber: number | null;
  newNumber: number | null;
  text: string;
}

export interface UnifiedDiff {
  lines: DiffLine[];
  additions: number;
  deletions: number;
}

function splitLines(value: string): string[] {
  const normalized = value.replace(/\r\n/g, '\n');
  if (normalized.length === 0) return [];
  const lines = normalized.split('\n');
  // A trailing newline should not create a phantom final line.
  if (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
  return lines;
}

/** Builds a line-by-line unified diff (equal / added / removed) with line numbers. */
export function buildUnifiedDiff(oldText: string, newText: string): UnifiedDiff {
  const parts = diffLines(oldText.replace(/\r\n/g, '\n'), newText.replace(/\r\n/g, '\n'));
  const lines: DiffLine[] = [];
  let oldNumber = 1;
  let newNumber = 1;
  let additions = 0;
  let deletions = 0;

  for (const part of parts) {
    const partLines = splitLines(part.value);
    for (const text of partLines) {
      if (part.added) {
        lines.push({ kind: 'added', oldNumber: null, newNumber, text });
        newNumber += 1;
        additions += 1;
      } else if (part.removed) {
        lines.push({ kind: 'removed', oldNumber, newNumber: null, text });
        oldNumber += 1;
        deletions += 1;
      } else {
        lines.push({ kind: 'equal', oldNumber, newNumber, text });
        oldNumber += 1;
        newNumber += 1;
      }
    }
  }

  return { lines, additions, deletions };
}

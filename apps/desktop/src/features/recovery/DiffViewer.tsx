import { useMemo } from 'react';
import { buildUnifiedDiff } from '../../lib/diff';
import type { DiffLineKind } from '../../lib/diff';

export interface DiffViewerProps {
  oldText: string;
  newText: string;
  oldLabel: string;
  newLabel: string;
  className?: string;
}

const SIGN: Record<DiffLineKind, string> = {
  equal: ' ',
  added: '+',
  removed: '-',
};

export function DiffViewer({
  oldText,
  newText,
  oldLabel,
  newLabel,
  className,
}: DiffViewerProps) {
  const diff = useMemo(() => buildUnifiedDiff(oldText, newText), [oldText, newText]);
  const identical = diff.lines.every((line) => line.kind === 'equal');

  return (
    <div className={`pyr-diff${className ? ` ${className}` : ''}`} data-testid="diff-viewer">
      <div className="pyr-diff__header">
        <div className="pyr-diff__label">
          <span className="pyr-diff__label-old">{oldLabel}</span>
          <span className="pyr-diff__arrow" aria-hidden="true">
            →
          </span>
          <span className="pyr-diff__label-new">{newLabel}</span>
        </div>
        <div className="pyr-diff__stats">
          <span className="pyr-diff__stat pyr-diff__stat--added">+{diff.additions}</span>
          <span className="pyr-diff__stat pyr-diff__stat--removed">-{diff.deletions}</span>
        </div>
      </div>
      {identical ? (
        <p className="pyr-diff__empty">No differences — the contents are identical.</p>
      ) : (
        <div className="pyr-diff__body" role="table" aria-label="Line-by-line diff">
          {diff.lines.map((line, index) => (
            <div
              key={`${line.kind}-${index}-${line.oldNumber ?? 'x'}-${line.newNumber ?? 'x'}`}
              className={`pyr-diff__line pyr-diff__line--${line.kind}`}
              role="row"
            >
              <span className="pyr-diff__ln" aria-hidden="true">
                {line.oldNumber ?? ''}
              </span>
              <span className="pyr-diff__ln" aria-hidden="true">
                {line.newNumber ?? ''}
              </span>
              <span className="pyr-diff__sign" aria-hidden="true">
                {SIGN[line.kind]}
              </span>
              <span className="pyr-diff__text">{line.text || ' '}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

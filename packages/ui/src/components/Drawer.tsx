import { useEffect, useId } from 'react';
import type { CSSProperties, ReactNode } from 'react';
import { X } from 'lucide-react';

export interface DrawerProps {
  open: boolean;
  onClose: () => void;
  title?: ReactNode;
  side?: 'left' | 'right';
  width?: number | string;
  children?: ReactNode;
  dismissible?: boolean;
}

export function Drawer({
  open,
  onClose,
  title,
  side = 'right',
  width = 320,
  children,
  dismissible = true,
}: DrawerProps) {
  const titleId = useId();

  useEffect(() => {
    if (!open) return;
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && dismissible) {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [open, dismissible, onClose]);

  if (!open) return null;

  const panelStyle: CSSProperties = {
    width: typeof width === 'number' ? `${width}px` : width,
  };

  return (
    <div
      className="pyr-modal-backdrop"
      onMouseDown={(event) => {
        if (dismissible && event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className={`pyr-drawer-panel pyr-drawer-panel--${side}`}
        style={panelStyle}
        role="dialog"
        aria-modal="true"
        aria-labelledby={title ? titleId : undefined}
      >
        <div className="pyr-drawer__header">
          {title ? (
            <h2 id={titleId} className="pyr-drawer__title">
              {title}
            </h2>
          ) : (
            <span />
          )}
          {dismissible ? (
            <button
              type="button"
              className="pyr-btn pyr-btn--ghost pyr-btn--sm"
              aria-label="Close drawer"
              onClick={onClose}
            >
              <X size={16} strokeWidth={1.6} />
            </button>
          ) : null}
        </div>
        <div className="pyr-drawer__body">{children}</div>
      </div>
    </div>
  );
}

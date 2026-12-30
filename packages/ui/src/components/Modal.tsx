import { useEffect, useId, useRef } from 'react';
import type { ReactNode } from 'react';
import { X } from 'lucide-react';

export interface ModalProps {
  open: boolean;
  onClose: () => void;
  title?: ReactNode;
  children?: ReactNode;
  footer?: ReactNode;
  size?: 'sm' | 'md' | 'lg';
  /** Prevent closing via backdrop / Escape (e.g. while a save is running). */
  dismissible?: boolean;
}

export function Modal({
  open,
  onClose,
  title,
  children,
  footer,
  size = 'md',
  dismissible = true,
}: ModalProps) {
  const titleId = useId();
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && dismissible) {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener('keydown', handleKey);
    const previouslyFocused = document.activeElement as HTMLElement | null;
    panelRef.current?.focus();
    return () => {
      window.removeEventListener('keydown', handleKey);
      previouslyFocused?.focus?.();
    };
  }, [open, dismissible, onClose]);

  if (!open) return null;

  return (
    <div
      className="pyr-modal-backdrop"
      onMouseDown={(event) => {
        if (dismissible && event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        className={`pyr-modal${size !== 'md' ? ` pyr-modal--${size}` : ''}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={title ? titleId : undefined}
        tabIndex={-1}
      >
        {(title || dismissible) && (
          <div className="pyr-modal__header">
            {title ? (
              <h2 id={titleId} className="pyr-modal__title">
                {title}
              </h2>
            ) : (
              <span />
            )}
            {dismissible ? (
              <button
                type="button"
                className="pyr-btn pyr-btn--ghost pyr-btn--sm"
                aria-label="Close dialog"
                onClick={onClose}
              >
                <X size={16} strokeWidth={1.6} />
              </button>
            ) : null}
          </div>
        )}
        <div className="pyr-modal__body">{children}</div>
        {footer ? <div className="pyr-modal__footer">{footer}</div> : null}
      </div>
    </div>
  );
}

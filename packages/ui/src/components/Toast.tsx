import { X } from 'lucide-react';

export type ToastTone = 'info' | 'success' | 'error' | 'warning';

export interface ToastProps {
  message: string;
  tone?: ToastTone;
  onDismiss?: () => void;
}

export function Toast({ message, tone = 'info', onDismiss }: ToastProps) {
  const classes = ['pyr-toast', tone !== 'info' ? `pyr-toast--${tone}` : null]
    .filter(Boolean)
    .join(' ');
  return (
    <div className={classes} role={tone === 'error' ? 'alert' : 'status'}>
      <span className="pyr-toast__message">{message}</span>
      {onDismiss ? (
        <button type="button" className="pyr-toast__dismiss" aria-label="Dismiss" onClick={onDismiss}>
          <X size={14} strokeWidth={1.6} />
        </button>
      ) : null}
    </div>
  );
}

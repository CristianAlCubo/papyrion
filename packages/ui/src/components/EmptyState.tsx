import type { ReactNode } from 'react';

export interface EmptyStateProps {
  icon?: ReactNode;
  title: string;
  description?: string;
  action?: ReactNode;
  className?: string;
}

export function EmptyState({ icon, title, description, action, className }: EmptyStateProps) {
  const classes = ['pyr-empty', className].filter(Boolean).join(' ');
  return (
    <div className={classes}>
      {icon ? <div className="pyr-empty__icon">{icon}</div> : null}
      <h3 className="pyr-empty__title">{title}</h3>
      {description ? <p className="pyr-empty__description">{description}</p> : null}
      {action ? <div className="pyr-empty__action">{action}</div> : null}
    </div>
  );
}

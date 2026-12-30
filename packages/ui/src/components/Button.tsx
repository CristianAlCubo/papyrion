import { forwardRef } from 'react';
import type { ButtonHTMLAttributes, ReactNode } from 'react';

export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger';
export type ButtonSize = 'sm' | 'md';

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  leftIcon?: ReactNode;
  rightIcon?: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = 'secondary', size = 'md', leftIcon, rightIcon, className, children, type, ...rest },
  ref,
) {
  const classes = ['pyr-btn', `pyr-btn--${variant}`, `pyr-btn--${size}`, className]
    .filter(Boolean)
    .join(' ');

  return (
    <button ref={ref} type={type ?? 'button'} className={classes} {...rest}>
      {leftIcon ? <span className="pyr-btn__icon">{leftIcon}</span> : null}
      {children}
      {rightIcon ? <span className="pyr-btn__icon">{rightIcon}</span> : null}
    </button>
  );
});

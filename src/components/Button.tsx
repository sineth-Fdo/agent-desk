import type { ComponentProps } from 'react';

const styles = {
  default: 'border-line hover:bg-raised',
  primary: 'border-accent bg-accent text-bg font-medium hover:opacity-90',
  danger: 'border-danger text-danger hover:bg-raised',
};

interface Props extends ComponentProps<'button'> {
  variant?: keyof typeof styles;
}

export function Button({ variant = 'default', ...props }: Props) {
  return (
    <button
      type="button"
      {...props}
      className={`shrink-0 rounded-md border px-3 py-1.5 disabled:opacity-50 ${styles[variant]}`}
    />
  );
}

import type { ComponentProps } from 'react';

const styles = {
  default: 'border-line hover:bg-raised',
  primary: 'border-accent bg-accent text-bg font-medium hover:opacity-90',
  danger: 'border-danger text-danger hover:bg-raised',
};

interface Props extends Omit<ComponentProps<'button'>, 'disabled'> {
  variant?: keyof typeof styles;
  /**
   * The action is running. Clicks are ignored, but the button keeps keyboard focus. The `disabled`
   * attribute would take it away, and the user would have to start again at the top of the window.
   */
  busy?: boolean;
}

export function Button({ variant = 'default', busy = false, onClick, ...props }: Props) {
  return (
    <button
      type="button"
      {...props}
      aria-disabled={busy}
      onClick={(event) => {
        // Also stops a form from being submitted twice.
        if (busy) event.preventDefault();
        else onClick?.(event);
      }}
      className={`shrink-0 rounded-md border px-3 py-1.5 aria-disabled:opacity-50 ${styles[variant]}`}
    />
  );
}

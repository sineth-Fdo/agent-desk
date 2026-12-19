import type { ComponentProps } from 'react';
import { Link } from 'react-router';

const styles = {
  default: 'border-line hover:bg-raised',
  primary: 'border-accent bg-accent text-bg font-medium hover:opacity-90',
  danger: 'border-danger text-danger hover:bg-raised',
};

const base = 'shrink-0 rounded-md border px-3 py-1.5';

interface Props extends Omit<ComponentProps<'button'>, 'disabled'> {
  variant?: keyof typeof styles;
  /**
   * The action is running or not possible right now. Clicks are ignored, but the button keeps
   * keyboard focus. The `disabled` attribute would take it away, and the user would have to start
   * again at the top of the window.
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
      className={`${base} aria-disabled:opacity-50 ${styles[variant]}`}
    />
  );
}

/** Looks like a button, but opens another screen. */
export function ButtonLink({
  variant = 'default',
  ...props
}: ComponentProps<typeof Link> & { variant?: keyof typeof styles }) {
  return <Link {...props} draggable={false} className={`${base} ${styles[variant]}`} />;
}

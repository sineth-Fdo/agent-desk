import type { ReactNode } from 'react';

interface Props {
  title: string;
  /** Shown to the right of the title. */
  actions?: ReactNode;
  /** Uses the whole height of the window, for content that scrolls by itself. */
  fill?: boolean;
  children: ReactNode;
}

export function Screen({ title, actions, fill = false, children }: Props) {
  return (
    <div className={`flex flex-col gap-5 p-6 ${fill ? 'h-full' : ''}`}>
      <header className="flex min-h-8 items-center justify-between gap-4">
        <h1 className="text-lg font-semibold wrap-anywhere">{title}</h1>
        {actions}
      </header>
      {children}
    </div>
  );
}

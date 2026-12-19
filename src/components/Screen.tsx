import type { ReactNode } from 'react';

export function Screen({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-5 p-6">
      <h1 className="text-lg font-semibold">{title}</h1>
      {children}
    </div>
  );
}

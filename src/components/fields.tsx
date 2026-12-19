import { useId, type ComponentProps } from 'react';

const inputStyle =
  'border-line bg-bg w-full min-w-0 rounded-md border px-3 py-1.5 font-normal select-text';

export function TextField({ label, ...props }: ComponentProps<'input'> & { label: string }) {
  const id = useId();
  return (
    <div className="w-full min-w-0">
      <label htmlFor={id} className="text-muted mb-1 block text-xs">
        {label}
      </label>
      <input id={id} autoComplete="off" {...props} className={inputStyle} />
    </div>
  );
}

export function TextArea({ label, ...props }: ComponentProps<'textarea'> & { label: string }) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="text-muted mb-1 block text-xs">
        {label}
      </label>
      <textarea id={id} rows={3} {...props} className={`${inputStyle} block resize-y`} />
    </div>
  );
}

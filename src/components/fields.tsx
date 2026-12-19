import { ChevronDown } from 'lucide-react';
import { useId, type ComponentProps, type ReactNode } from 'react';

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

export function Select({ label, ...props }: ComponentProps<'select'> & { label: string }) {
  const id = useId();
  return (
    <div>
      <label htmlFor={id} className="text-muted mb-1 block text-xs">
        {label}
      </label>
      <div className="relative">
        {/* Without this, the system draws it in its own colors and size. */}
        <select id={id} {...props} className={`${inputStyle} appearance-none pr-8`} />
        <ChevronDown
          size={16}
          aria-hidden
          className="text-muted pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2"
        />
      </div>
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

interface FieldGroupProps {
  legend: string;
  role?: 'group' | 'radiogroup';
  children: ReactNode;
}

/** Not a `fieldset`: WebKitGTK counts the height of a `legend` twice until the next layout, so that
 * everything below moves up at the first click. */
export function FieldGroup({ legend, role = 'group', children }: FieldGroupProps) {
  const id = useId();
  return (
    <div role={role} aria-labelledby={id} className="min-w-0">
      <div id={id} className="text-muted mb-1 text-xs">
        {legend}
      </div>
      {children}
    </div>
  );
}

interface CheckboxListProps<Item extends { id: string }> {
  legend: string;
  /** Shown instead of an empty list. */
  empty: ReactNode;
  items: Item[];
  chosen: ReadonlySet<string>;
  onChange: (chosen: ReadonlySet<string>) => void;
  /** Describes an item. Also read out as the name of its checkbox. */
  children: (item: Item) => ReactNode;
}

export function CheckboxList<Item extends { id: string }>(props: CheckboxListProps<Item>) {
  const toggle = (id: string) => {
    const next = new Set(props.chosen);
    if (!next.delete(id)) next.add(id);
    props.onChange(next);
  };
  return (
    <FieldGroup legend={props.legend}>
      {props.items.length === 0 ? (
        <p>{props.empty}</p>
      ) : (
        <ul className="border-line bg-panel divide-line divide-y rounded-md border">
          {props.items.map((item) => (
            <li key={item.id}>
              <label className="hover:bg-raised flex cursor-pointer items-center gap-4 px-4 py-3">
                <input
                  type="checkbox"
                  className="accent-accent size-4 shrink-0"
                  checked={props.chosen.has(item.id)}
                  onChange={() => toggle(item.id)}
                />
                {props.children(item)}
              </label>
            </li>
          ))}
        </ul>
      )}
    </FieldGroup>
  );
}

/**
 * For a message at the end of a form, which can be out of sight when the form is sent with Enter.
 * Use it as a `ref`.
 */
export const scrollIntoView = (element: HTMLElement | null) =>
  element?.scrollIntoView({ block: 'nearest' });

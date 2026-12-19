import { useId, type ReactNode } from 'react';

import { Button } from './Button';
import { ErrorNotice } from './ErrorNotice';

interface Props {
  /** The question, including what will and will not be lost. */
  children: ReactNode;
  confirmLabel: string;
  errorTitle: string;
  error: Error | null;
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Asks before an action that removes something. The safe choice has the focus. */
export function Confirmation(props: Props) {
  const textId = useId();
  return (
    <div
      role="group"
      aria-labelledby={textId}
      onKeyDown={(event) => {
        if (event.key === 'Escape') props.onCancel();
      }}
    >
      <p id={textId} className="wrap-anywhere">
        {props.children}
      </p>
      <div className="mt-2 flex gap-2">
        <Button variant="danger" busy={props.busy} onClick={props.onConfirm}>
          {props.confirmLabel}
        </Button>
        <Button autoFocus onClick={props.onCancel}>
          Cancel
        </Button>
      </div>
      {props.error && (
        <div className="mt-3">
          <ErrorNotice title={props.errorTitle} error={props.error} />
        </div>
      )}
    </div>
  );
}

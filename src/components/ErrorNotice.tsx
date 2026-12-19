import { IpcError } from '../services/ipc';
import type { AppError } from '../types/generated/AppError';

interface Props {
  title: string;
  error: Error;
  onRetry?: () => void;
}

/** The database is opened once, at startup, so only a restart can fix these. */
const needsRestart: AppError['code'][] = ['DATABASE_TOO_NEW', 'DATABASE_UNAVAILABLE'];

export function ErrorNotice({ title, error, onRetry }: Props) {
  const canRetry = !(error instanceof IpcError && needsRestart.includes(error.code));
  const details = error instanceof IpcError ? error.details : undefined;
  return (
    <div role="alert" className="border-danger bg-panel max-w-3xl rounded-md border p-4">
      <p className="text-danger font-medium">{title}</p>
      <p className="mt-1">{error.message}</p>
      {details && (
        <p className="text-muted mt-2 font-mono text-[13px] break-all select-text">{details}</p>
      )}
      {onRetry && canRetry && (
        <button
          type="button"
          onClick={onRetry}
          className="border-line hover:bg-raised mt-3 rounded-md border px-3 py-1.5"
        >
          Try again
        </button>
      )}
    </div>
  );
}

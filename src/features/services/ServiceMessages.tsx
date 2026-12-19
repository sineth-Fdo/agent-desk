import { ErrorNotice } from '../../components/ErrorNotice';
import type { ServiceStatus } from '../../types/generated/ServiceStatus';

interface Props {
  status: ServiceStatus | undefined;
  /** Why the last request was refused. */
  error: Error | null;
}

/** What went wrong with a service, if anything. */
export function ServiceMessages({ status, error }: Props) {
  return (
    <>
      {status?.failure && (
        <p className="text-danger wrap-anywhere select-text">{status.failure.message}</p>
      )}
      {status?.state === 'unknown' && (
        <p className="text-muted">
          AgentDesk did not close normally while this service was running. Its output cannot be shown
          any more. Stop it to start it again.
        </p>
      )}
      {error && <ErrorNotice title="That did not work" error={error} />}
    </>
  );
}

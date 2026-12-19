import type { ServiceState } from '../../types/generated/ServiceState';
import type { ServiceStatus } from '../../types/generated/ServiceStatus';

const labels: Record<ServiceState, string> = {
  stopped: 'Stopped',
  starting: 'Starting…',
  running: 'Running',
  stopping: 'Stopping…',
  failed: 'Failed',
  unknown: 'Left from an earlier session',
};

const colors: Record<ServiceState, string> = {
  stopped: 'text-muted',
  starting: 'text-muted',
  running: 'text-accent',
  stopping: 'text-muted',
  failed: 'text-danger',
  unknown: 'text-danger',
};

export function ServiceStatusText({ status }: { status: ServiceStatus | undefined }) {
  if (!status) return null;
  const { state, ports, forced } = status;
  return (
    <span className={`text-xs ${colors[state]}`}>
      {labels[state]}
      {ports.length > 0 && ` on port ${ports.join(', ')}`}
      {state === 'stopped' && forced && ' (had to be killed)'}
    </span>
  );
}

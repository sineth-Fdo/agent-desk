import type { RunOutcome } from '../../types/generated/RunOutcome';
import type { SessionState } from '../../types/generated/SessionState';
import type { SessionStatus } from '../../types/generated/SessionStatus';

const labels: Record<SessionState, string> = {
  idle: 'Ready',
  running: 'Working…',
  awaitingApproval: 'Waits for your approval',
  stopping: 'Stopping…',
  failed: 'Failed',
  unknown: 'Still running from before',
};

const colors: Record<SessionState, string> = {
  idle: 'text-muted',
  running: 'text-accent',
  awaitingApproval: 'text-danger',
  stopping: 'text-muted',
  failed: 'text-danger',
  unknown: 'text-danger',
};

const outcomes: Record<RunOutcome, string> = {
  completed: 'Done',
  failed: 'Failed',
  stopped: 'Stopped',
  lost: 'Interrupted',
};

interface Props {
  status: SessionStatus | undefined;
  /** How the latest run ended. Shown while nothing is going on. */
  lastOutcome: RunOutcome | null;
}

export function SessionStatusText({ status, lastOutcome }: Props) {
  if (!status) return null;
  const { state } = status;
  const label = state === 'idle' && lastOutcome ? outcomes[lastOutcome] : labels[state];
  return <span className={`text-xs ${colors[state]}`}>{label}</span>;
}

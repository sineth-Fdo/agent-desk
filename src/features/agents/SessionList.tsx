import { Link } from 'react-router';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { LoadState } from '../../components/LoadState';
import { formatTime } from '../../lib/time';
import type { Session } from '../../types/generated/Session';
import type { SessionStatus } from '../../types/generated/SessionStatus';
import { SessionStatusText } from './SessionStatusText';
import { isActive, useSessionStatuses, useStopSession } from './useSessions';

interface Props {
  sessions: Session[];
  /** Shown with each session if the list has sessions of several projects. */
  projectNames?: ReadonlyMap<string, string>;
}

export function SessionList({ sessions, projectNames }: Props) {
  const { statusOf, error, retry } = useSessionStatuses();
  return (
    <>
      <LoadState
        title="The state of the sessions could not be loaded"
        isLoading={false}
        error={error}
        retry={retry}
      />
      <ul
        aria-label="Sessions"
        className="border-line bg-panel divide-line divide-y rounded-md border"
      >
        {sessions.map((session) => (
          <SessionItem
            key={session.id}
            session={session}
            projectName={projectNames?.get(session.projectId)}
            status={statusOf(session.id)}
          />
        ))}
      </ul>
    </>
  );
}

interface ItemProps {
  session: Session;
  projectName: string | undefined;
  status: SessionStatus | undefined;
}

function SessionItem({ session, projectName, status }: ItemProps) {
  const stop = useStopSession(session.id);
  return (
    <li aria-label={session.title} className="flex flex-col gap-2 px-4 py-3">
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <Link
              to={`/agents/sessions/${session.id}`}
              draggable={false}
              className="font-medium wrap-anywhere hover:underline"
            >
              {session.title}
            </Link>
            <SessionStatusText status={status} lastOutcome={session.lastOutcome} />
          </div>
          <p className="text-muted mt-0.5 text-xs wrap-anywhere">
            {session.agentName}
            {projectName && ` in ${projectName}`} ·{' '}
            {formatTime(status?.lastActivityAt ?? session.lastActivityAt)}
          </p>
        </div>
        {status && isActive(status.state) && (
          <Button busy={status.state === 'stopping'} onClick={() => stop.mutate(false)}>
            Stop
          </Button>
        )}
      </div>
      {stop.error && <ErrorNotice title="The agent was not stopped" error={stop.error} />}
    </li>
  );
}

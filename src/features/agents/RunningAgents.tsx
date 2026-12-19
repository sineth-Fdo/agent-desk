import { Link } from 'react-router';

import { SessionStatusText } from './SessionStatusText';
import { isActive, useLiveSessions } from './useSessions';

/** The agents that work or need attention right now, for the dashboard. */
export function RunningAgents() {
  const { isPending, error, shown } = useLiveSessions(
    ({ status }) => isActive(status.state) || status.state === 'failed',
  );
  if (isPending) return null;
  return (
    <section aria-labelledby="agents-heading">
      <h2 id="agents-heading" className="mb-2 font-medium">
        Agents
      </h2>
      {error ? (
        <p className="text-danger">The sessions could not be loaded.</p>
      ) : shown.length === 0 ? (
        <p className="text-muted">None are working.</p>
      ) : (
        <ul aria-label="Working agents" className="flex flex-col gap-1">
          {shown.map(({ id, agentName, title, status, lastOutcome }) => (
            <li key={id} className="flex flex-wrap items-center gap-x-3">
              <span className="wrap-anywhere">{agentName}</span>
              <Link
                to={`/agents/sessions/${id}`}
                draggable={false}
                className="wrap-anywhere hover:underline"
              >
                {title}
              </Link>
              <SessionStatusText status={status} lastOutcome={lastOutcome} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

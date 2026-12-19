import { Link, useLocation } from 'react-router';

import { useLiveSessions } from './useSessions';

/** Tells the user on every screen that an agent cannot go on without a decision. */
export function ApprovalBanner() {
  const { pathname } = useLocation();
  const { shown } = useLiveSessions(({ status }) => status.state === 'awaitingApproval');
  const elsewhere = shown.filter(({ id }) => pathname !== `/agents/sessions/${id}`);
  return (
    <div role="status">
      {elsewhere.length > 0 && (
        <ul className="border-danger bg-panel border-b px-6 py-2">
          {elsewhere.map(({ id, agentName, title }) => (
            <li key={id} className="wrap-anywhere">
              {agentName} waits for your approval:{' '}
              <Link
                to={`/agents/sessions/${id}`}
                draggable={false}
                className="text-accent underline"
              >
                {title}
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

import { useMutation } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';

import { Button } from '../../components/Button';
import { Screen } from '../../components/Screen';
import { ipc } from '../../services/ipc';
import { SessionStatusText } from '../agents/SessionStatusText';
import { isActive as isWorking, useLiveSessions } from '../agents/useSessions';
import { ServiceStatusText } from './ServiceStatusText';
import { isActive, useServices, useServiceStatuses } from './useServices';

/** Replaces everything else while AgentDesk stops its processes. Then the window closes. */
export function ClosingScreen() {
  const services = useServices();
  const { statusOf } = useServiceStatuses();
  const agents = useLiveSessions(({ status }) => isWorking(status.state));
  const force = useMutation({ mutationFn: ipc.forceClose });
  const content = useRef<HTMLElement>(null);
  useEffect(() => content.current?.focus(), []);

  return (
    <main ref={content} tabIndex={-1} className="h-screen overflow-auto outline-none">
      <Screen title="Closing…">
        <p>AgentDesk closes when these have stopped:</p>
        <ul aria-label="Still running" className="flex flex-col gap-1">
          {services.data?.map(({ id, name }) => {
            const status = statusOf(id);
            return status && isActive(status.state) ? (
              <li key={id} className="flex items-center gap-3">
                <span className="wrap-anywhere">{name}</span>
                <ServiceStatusText status={status} />
              </li>
            ) : null;
          })}
          {agents.shown.map(({ id, agentName, title, status, lastOutcome }) => (
            <li key={id} className="flex items-center gap-3">
              <span className="wrap-anywhere">
                {agentName}: {title}
              </span>
              <SessionStatusText status={status} lastOutcome={lastOutcome} />
            </li>
          ))}
        </ul>
        <div className="flex">
          <Button variant="danger" busy={!force.isIdle} onClick={() => force.mutate()}>
            Kill them now
          </Button>
        </div>
      </Screen>
    </main>
  );
}

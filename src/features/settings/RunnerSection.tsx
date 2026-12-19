import { useQuery } from '@tanstack/react-query';

import { combineQueries, LoadState } from '../../components/LoadState';
import { queryKeys } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';

/** How services and agents run on this computer. */
export function RunnerSection() {
  const runner = useQuery({ queryKey: queryKeys.runner, queryFn: ipc.runnerStatus });
  return (
    <section aria-labelledby="runner-heading" className="max-w-prose">
      <h2 id="runner-heading" className="mb-2 font-medium">
        Running services and agents
      </h2>
      <LoadState title="The status could not be loaded" {...combineQueries(runner)} />
      {runner.data && (
        <>
          {runner.data.containment === 'scope' ? (
            <p>Each one runs in its own systemd scope, so a stop reaches all its processes.</p>
          ) : (
            <p className="text-danger">
              This session has no systemd user manager. AgentDesk can miss processes that clear
              their environment when it stops a service or an agent.
            </p>
          )}
          {runner.data.environmentProblem === null ? (
            <p className="mt-1">
              They get the environment of your login shell, as it was when AgentDesk started.
            </p>
          ) : (
            <p className="text-danger mt-1">
              {runner.data.environmentProblem} Services and agents get the environment that
              AgentDesk was started with, and may not find programs such as node or bun.
            </p>
          )}
        </>
      )}
    </section>
  );
}

import { ButtonLink } from '../../components/Button';
import { combineQueries, LoadState } from '../../components/LoadState';
import { Screen } from '../../components/Screen';
import type { Agent } from '../../types/generated/Agent';
import { useProjects } from '../projects/useProjects';
import { permissionModes } from './permissionModes';
import { RuntimeNotice } from './RuntimeNotice';
import { SessionList } from './SessionList';
import { useAgents } from './useAgents';
import { useSessions } from './useSessions';

export function AgentsScreen() {
  const agents = useAgents();
  const sessions = useSessions();
  const projects = useProjects();
  const names = new Map(projects.data?.map(({ id, name }) => [id, name]));
  const canStart = agents.data && agents.data.length > 0;

  return (
    <Screen
      title="AI Agents"
      actions={
        <div className="flex gap-2">
          <ButtonLink variant={canStart ? 'default' : 'primary'} to="/agents/new">
            New agent
          </ButtonLink>
          {canStart && (
            <ButtonLink variant="primary" to="/agents/sessions/new">
              New session
            </ButtonLink>
          )}
        </div>
      }
    >
      <RuntimeNotice />
      <LoadState
        title="The agents could not be loaded"
        {...combineQueries(agents, sessions, projects)}
      />
      {sessions.data && canStart && (
        <section aria-labelledby="sessions-heading">
          <h2 id="sessions-heading" className="mb-2 font-medium">
            Sessions
          </h2>
          {sessions.data.length === 0 ? (
            <p className="text-muted max-w-prose">
              No sessions yet. A session is a conversation with an agent about one project. Several
              can run at the same time.
            </p>
          ) : (
            <SessionList sessions={sessions.data} projectNames={names} />
          )}
        </section>
      )}
      {agents.data && (
        <section aria-labelledby="agents-heading">
          <h2 id="agents-heading" className="mb-2 font-medium">
            Agents
          </h2>
          {agents.data.length === 0 ? (
            <p className="text-muted max-w-prose">
              No agents yet. An agent is a role, such as “Backend Developer”, with its own
              instructions and permissions. You choose the project when you start a session.
            </p>
          ) : (
            <ul
              aria-label="Agents"
              className="border-line bg-panel divide-line divide-y rounded-md border"
            >
              {agents.data.map((agent) => (
                <AgentItem key={agent.id} agent={agent} />
              ))}
            </ul>
          )}
        </section>
      )}
    </Screen>
  );
}

function AgentItem({ agent }: { agent: Agent }) {
  return (
    <li aria-label={agent.name} className="flex items-center gap-4 px-4 py-3">
      <div className="min-w-0 flex-1">
        <p className="font-medium wrap-anywhere">{agent.name}</p>
        <p className="text-muted mt-0.5 text-xs wrap-anywhere">
          {permissionModes[agent.permissionMode].label} · {agent.model ?? 'Default model'}
        </p>
      </div>
      <div className="flex gap-2">
        <ButtonLink to={`/agents/${agent.id}/edit`}>Edit</ButtonLink>
        <ButtonLink to={`/agents/sessions/new?agent=${agent.id}`}>New session</ButtonLink>
      </div>
    </li>
  );
}

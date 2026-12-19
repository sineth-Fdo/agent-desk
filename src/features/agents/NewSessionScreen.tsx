import { useState, type SyntheticEvent } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { scrollIntoView, Select, TextArea } from '../../components/fields';
import { combineQueries, LoadState } from '../../components/LoadState';
import { Screen } from '../../components/Screen';
import type { Agent } from '../../types/generated/Agent';
import type { Project } from '../../types/generated/Project';
import { useProjects } from '../projects/useProjects';
import { permissionModes } from './permissionModes';
import { RuntimeNotice } from './RuntimeNotice';
import { SharedProjectNotice } from './SharedProjectNotice';
import { submitOnCtrlEnter } from './submitOnCtrlEnter';
import { TrustSection } from './TrustSection';
import { useAgents } from './useAgents';
import { useCreateSession } from './useSessions';

/** The address can name an agent and a project to begin with. */
export function NewSessionScreen() {
  const agents = useAgents();
  const projects = useProjects();
  const available = projects.data?.filter(({ status }) => status === 'available');

  return (
    <Screen title="New session">
      <RuntimeNotice />
      <LoadState
        title="The agents and projects could not be loaded"
        {...combineQueries(agents, projects)}
      />
      {agents.data?.length === 0 && (
        <Missing text="There are no agents yet." to="/agents/new" action="Create an agent" />
      )}
      {available?.length === 0 && (
        <Missing text="There is no project to work in." to="/projects" action="Add a project" />
      )}
      {agents.data && agents.data.length > 0 && available && available.length > 0 && (
        <SessionForm agents={agents.data} projects={available} />
      )}
    </Screen>
  );
}

function Missing({ text, to, action }: { text: string; to: string; action: string }) {
  return (
    <p>
      {text}{' '}
      <Link to={to} draggable={false} className="text-accent underline">
        {action}
      </Link>
    </p>
  );
}

function SessionForm({ agents, projects }: { agents: Agent[]; projects: Project[] }) {
  const [address] = useSearchParams();
  const [agentId, setAgentId] = useState(address.get('agent') ?? '');
  const [projectId, setProjectId] = useState(address.get('project') ?? '');
  const [prompt, setPrompt] = useState('');
  const create = useCreateSession();
  const navigate = useNavigate();
  // What was chosen can disappear, or the address can be wrong.
  const agent = agents.find(({ id }) => id === agentId) ?? agents[0];
  const project = projects.find(({ id }) => id === projectId) ?? projects[0];
  if (!agent || !project) return null;

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    create.mutate(
      { agentId: agent.id, projectId: project.id, prompt },
      { onSuccess: (id) => void navigate(`/agents/sessions/${id}`, { replace: true }) },
    );
  };

  return (
    <form onSubmit={submit} className="flex max-w-3xl flex-col gap-5">
      <div>
        <Select label="Agent" value={agent.id} onChange={(event) => setAgentId(event.target.value)}>
          {agents.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </Select>
        <p className="text-muted mt-1 text-xs">{permissionModes[agent.permissionMode].meaning}</p>
      </div>
      <div>
        <Select
          label="Project"
          value={project.id}
          onChange={(event) => setProjectId(event.target.value)}
        >
          {projects.map(({ id, name }) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </Select>
        <p className="text-muted mt-1 font-mono text-xs break-all">{project.path}</p>
      </div>
      <TrustSection key={project.id} projectId={project.id} />
      <TextArea
        label="What should the agent do?"
        autoFocus
        rows={6}
        value={prompt}
        onChange={(event) => setPrompt(event.target.value)}
        onKeyDown={submitOnCtrlEnter}
      />
      <SharedProjectNotice projectId={project.id} />
      {create.isError && (
        <div ref={scrollIntoView}>
          <ErrorNotice title="The session was not started" error={create.error} />
        </div>
      )}
      <div className="flex gap-2">
        <Button type="submit" variant="primary" busy={create.isPending}>
          Start
        </Button>
        <ButtonLink to="/agents">Cancel</ButtonLink>
      </div>
    </form>
  );
}

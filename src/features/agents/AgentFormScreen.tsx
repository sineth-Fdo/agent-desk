import { useRef, useState, type SyntheticEvent } from 'react';
import { useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { Confirmation } from '../../components/Confirmation';
import { ErrorNotice } from '../../components/ErrorNotice';
import { FieldGroup, scrollIntoView, TextArea, TextField } from '../../components/fields';
import { combineQueries, LoadState } from '../../components/LoadState';
import { NotFoundScreen } from '../../components/NotFoundScreen';
import { Screen } from '../../components/Screen';
import type { Agent } from '../../types/generated/Agent';
import type { AgentDetails } from '../../types/generated/AgentDetails';
import type { PermissionMode } from '../../types/generated/PermissionMode';
import { permissionModes } from './permissionModes';
import { useAgents, useDeleteAgent, useSaveAgent } from './useAgents';

const newAgent: AgentDetails = {
  name: '',
  model: null,
  instructions: '',
  permissionMode: 'default',
};

/** Creates an agent, or edits the one whose ID is in the URL. */
export function AgentFormScreen() {
  const { agentId } = useParams();
  const agents = useAgents();
  const agent = agents.data?.find(({ id }) => id === agentId);
  const isNew = agentId === undefined;

  // After a failed refresh the list can be out of date, so it does not prove anything.
  if (!isNew && agents.data && !agents.error && !agent) {
    return <NotFoundScreen what="agent" backTo="/agents" backLabel="Show all agents" />;
  }
  return (
    <Screen title={isNew ? 'New agent' : 'Edit agent'}>
      {!isNew && <LoadState title="The agent could not be loaded" {...combineQueries(agents)} />}
      {(isNew || agent) && <AgentForm agent={agent} />}
    </Screen>
  );
}

function AgentForm({ agent }: { agent: Agent | undefined }) {
  // Refetching must not overwrite what the user is typing, so `agent` counts only once.
  const [details, setDetails] = useState<AgentDetails>(() => {
    if (!agent) return newAgent;
    const { name, model, instructions, permissionMode } = agent;
    return { name, model, instructions, permissionMode };
  });
  const save = useSaveAgent();
  const navigate = useNavigate();
  const change = (changes: Partial<AgentDetails>) =>
    setDetails((previous) => ({ ...previous, ...changes }));

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    save.mutate(
      { id: agent?.id ?? null, details },
      { onSuccess: () => void navigate('/agents', { replace: true }) },
    );
  };

  return (
    <>
      <form onSubmit={submit} className="flex max-w-3xl flex-col gap-5">
        <TextField
          label="Name"
          autoFocus
          placeholder="Backend Developer"
          value={details.name}
          onChange={(event) => change({ name: event.target.value })}
        />
        <TextArea
          label="Instructions (optional)"
          rows={6}
          placeholder="You work on the API. Write a test for each change."
          value={details.instructions}
          onChange={(event) => change({ instructions: event.target.value })}
        />
        <FieldGroup legend="Permissions" role="radiogroup">
          <div className="border-line bg-panel divide-line divide-y rounded-md border">
            {Object.entries(permissionModes).map(([mode, { label, meaning }]) => (
              <label
                key={mode}
                className="hover:bg-raised flex cursor-pointer items-center gap-4 px-4 py-3"
              >
                <input
                  type="radio"
                  name="permission-mode"
                  className="accent-accent size-4 shrink-0"
                  checked={details.permissionMode === mode}
                  onChange={() => change({ permissionMode: mode as PermissionMode })}
                />
                <span>
                  {label}
                  <span className="text-muted block text-xs">{meaning}</span>
                </span>
              </label>
            ))}
          </div>
          <p className="text-muted mt-1 text-xs">
            Claude Code enforces these. Rules in your own Claude Code settings also apply.
          </p>
        </FieldGroup>
        <TextField
          label="Model (optional)"
          spellCheck={false}
          placeholder="sonnet"
          value={details.model ?? ''}
          onChange={(event) => change({ model: event.target.value })}
        />
        {save.isError && (
          <div ref={scrollIntoView}>
            <ErrorNotice title="The agent was not saved" error={save.error} />
          </div>
        )}
        {agent && (
          <p className="text-muted max-w-prose">
            Changes apply from the next prompt. Changed instructions apply to new sessions only.
          </p>
        )}
        <div className="flex gap-2">
          <Button type="submit" variant="primary" busy={save.isPending}>
            {agent ? 'Save' : 'Create agent'}
          </Button>
          <ButtonLink to="/agents">Cancel</ButtonLink>
        </div>
      </form>
      {agent && <DeleteAgent agent={agent} />}
    </>
  );
}

function DeleteAgent({ agent }: { agent: Agent }) {
  const [confirming, setConfirming] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const navigate = useNavigate();
  const remove = useDeleteAgent(() => void navigate('/agents', { replace: true }));
  return (
    <section className="border-line max-w-3xl border-t pt-5">
      <Button ref={button} onClick={() => setConfirming(true)}>
        Delete agent
      </Button>
      {confirming && (
        <div className="border-line bg-panel mt-3 rounded-md border p-4">
          <Confirmation
            confirmLabel={`Delete ${agent.name}`}
            errorTitle="The agent was not deleted"
            error={remove.error}
            busy={remove.isPending}
            onConfirm={() => remove.mutate(agent.id)}
            onCancel={() => {
              setConfirming(false);
              remove.reset();
              button.current?.focus();
            }}
          >
            Delete the agent {agent.name}? Its sessions stay readable, but cannot be continued. What
            it changed in your projects stays.
          </Confirmation>
        </div>
      )}
    </section>
  );
}

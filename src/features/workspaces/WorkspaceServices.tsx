import { useState } from 'react';
import { Link } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Select } from '../../components/fields';
import { combineQueries, LoadState } from '../../components/LoadState';
import type { Profile } from '../../types/generated/Profile';
import type { Service } from '../../types/generated/Service';
import { ServiceList } from '../services/ServiceList';
import { isActive, useServices, useServiceStatuses } from '../services/useServices';
import { useProfiles, useStartWorkspace, useStopWorkspace } from './useProfiles';
import type { WorkspaceWithProjects } from './useWorkspaces';

/** The services of the workspace's projects, and everything that concerns them as a group. */
export function WorkspaceServices({ workspace }: { workspace: WorkspaceWithProjects }) {
  const services = useServices();
  const profiles = useProfiles();
  const projectNames = new Map(workspace.projects.map(({ id, name }) => [id, name]));
  const own = services.data?.filter(({ projectId }) => projectNames.has(projectId));

  return (
    <section aria-labelledby="workspace-services">
      <h2 id="workspace-services" className="mb-2 font-medium">
        Services
      </h2>
      <div className="flex flex-col gap-3">
        <LoadState
          title="Services could not be loaded"
          {...combineQueries(services, profiles)}
        />
        {own?.length === 0 && (
          <p className="text-muted">
            No services yet. Open one of the projects below to add the commands you run in it.
          </p>
        )}
        {own && own.length > 0 && profiles.data && (
          <>
            <Controls
              workspaceId={workspace.id}
              services={own}
              profiles={profiles.data.filter(({ workspaceId }) => workspaceId === workspace.id)}
            />
            <ServiceList services={own} projectNames={projectNames} />
          </>
        )}
      </div>
    </section>
  );
}

interface ControlsProps {
  workspaceId: string;
  services: Service[];
  profiles: Profile[];
}

const ALL_SERVICES = '';

function Controls({ workspaceId, services, profiles }: ControlsProps) {
  // Until the user chooses, the default applies, even if that changes.
  const [choice, setChoice] = useState<string>();
  const { statusOf } = useServiceStatuses();
  const start = useStartWorkspace(workspaceId);
  const stop = useStopWorkspace(workspaceId);

  const chosen = profiles.find(({ id }) => id === choice);
  const selected =
    chosen ?? (choice === undefined ? profiles.find(({ isDefault }) => isDefault) : undefined);
  const included = selected
    ? services.filter(({ id }) => selected.serviceIds.includes(id))
    : services;
  const stateOf = ({ id }: Service) => statusOf(id)?.state ?? 'stopped';
  const canStart = included.some((service) => !isActive(stateOf(service)));
  const canStop = services.some((service) => isActive(stateOf(service)));
  const error = start.error ?? stop.error;

  return (
    <>
      <div className="flex flex-wrap items-end gap-2">
        {profiles.length > 0 && (
          <div className="w-56">
            <Select
              label="Profile"
              value={selected?.id ?? ALL_SERVICES}
              onChange={(event) => setChoice(event.target.value)}
            >
              <option value={ALL_SERVICES}>All services</option>
              {profiles.map(({ id, name }) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </Select>
          </div>
        )}
        <Button
          variant="primary"
          busy={start.isPending || !canStart}
          onClick={() => {
            stop.reset();
            start.mutate(selected?.id ?? null);
          }}
        >
          {selected ? 'Start profile' : 'Start all'}
        </Button>
        <Button
          busy={stop.isPending || !canStop}
          onClick={() => {
            start.reset();
            stop.mutate();
          }}
        >
          Stop all
        </Button>
        <span className="flex-1" />
        {selected && (
          <ButtonLink to={`/workspaces/${workspaceId}/profiles/${selected.id}`}>
            Edit profile
          </ButtonLink>
        )}
        <ButtonLink to={`/workspaces/${workspaceId}/profiles/new`}>New profile</ButtonLink>
      </div>
      {error && (
        <ErrorNotice
          title={start.error ? 'The services were not started' : 'The services were not stopped'}
          error={error}
        />
      )}
      {selected && included.length === 0 && (
        <p>
          This profile has no services.{' '}
          <Link
            to={`/workspaces/${workspaceId}/profiles/${selected.id}`}
            draggable={false}
            className="text-accent underline"
          >
            Choose some
          </Link>
        </p>
      )}
    </>
  );
}

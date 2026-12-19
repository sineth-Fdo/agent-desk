import { useState, type SyntheticEvent } from 'react';
import { useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { CheckboxList, scrollIntoView, TextField } from '../../components/fields';
import { combineQueries, LoadState } from '../../components/LoadState';
import { NotFoundScreen } from '../../components/NotFoundScreen';
import { Screen } from '../../components/Screen';
import { IpcError } from '../../services/ipc';
import type { Project } from '../../types/generated/Project';
import type { Service } from '../../types/generated/Service';
import type { ServiceDetails } from '../../types/generated/ServiceDetails';
import { useProjects } from '../projects/useProjects';
import { useSaveService, useServiceDetails, useServices } from './useServices';
import { VariablesField } from './VariablesField';

const newService: ServiceDetails = {
  name: '',
  command: '',
  workingSubdir: '',
  envFile: null,
  env: [],
  expectedPort: null,
  startupTimeoutMs: 60_000,
  stopTimeoutMs: 10_000,
  dependsOn: [],
};

/** Creates a service in a project, or edits the one whose ID is in the URL. */
export function ServiceFormScreen() {
  const { projectId = '', serviceId } = useParams();
  const projects = useProjects();
  const services = useServices();
  const details = useServiceDetails(serviceId);
  const isNew = serviceId === undefined;
  const initial = isNew ? newService : details.data;
  const project = projects.data?.find(({ id }) => id === projectId);

  if (projects.data && !projects.error && !project) {
    return <NotFoundScreen what="project" backTo="/projects" backLabel="Show all projects" />;
  }
  if (details.error instanceof IpcError && details.error.code === 'NOT_FOUND') {
    return (
      <NotFoundScreen
        what="service"
        backTo={`/projects/${projectId}`}
        backLabel="Show the project"
      />
    );
  }
  const loading = isNew
    ? combineQueries(projects, services)
    : combineQueries(projects, services, details);
  return (
    <Screen title={isNew ? 'New service' : 'Edit service'}>
      <LoadState title="The service could not be loaded" {...loading} />
      {project && services.data && projects.data && initial && (
        <ServiceForm
          serviceId={serviceId ?? null}
          project={project}
          initial={initial}
          others={services.data.filter(({ id }) => id !== serviceId)}
          projects={projects.data}
        />
      )}
    </Screen>
  );
}

interface Props {
  serviceId: string | null;
  project: Project;
  initial: ServiceDetails;
  /** Services that this one can depend on. */
  others: Service[];
  projects: Project[];
}

function ServiceForm({ serviceId, project, initial, others, projects }: Props) {
  // Refetching must not overwrite what the user is typing, so `initial` counts only once.
  const [details, setDetails] = useState(initial);
  const [port, setPort] = useState(initial.expectedPort?.toString() ?? '');
  const [startSeconds, setStartSeconds] = useState(String(initial.startupTimeoutMs / 1000));
  const [stopSeconds, setStopSeconds] = useState(String(initial.stopTimeoutMs / 1000));
  const save = useSaveService(project.id);
  const navigate = useNavigate();
  const change = (changes: Partial<ServiceDetails>) =>
    setDetails((previous) => ({ ...previous, ...changes }));

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    const complete: ServiceDetails = {
      ...details,
      expectedPort: port.trim() === '' ? null : toInteger(port, 65_535),
      startupTimeoutMs: toInteger(startSeconds, 1_000_000) * 1000,
      stopTimeoutMs: toInteger(stopSeconds, 1_000_000) * 1000,
      dependsOn: others.map(({ id }) => id).filter((id) => details.dependsOn.includes(id)),
    };
    save.mutate(
      { id: serviceId, details: complete },
      {
        onSuccess: (id) =>
          void navigate(`/projects/${project.id}/services/${id}`, { replace: true }),
      },
    );
  };

  return (
    <form onSubmit={submit} className="flex max-w-3xl flex-col gap-5">
      <TextField
        label="Name"
        autoFocus
        value={details.name}
        onChange={(event) => change({ name: event.target.value })}
      />
      <div>
        <TextField
          label="Command"
          spellCheck={false}
          placeholder="npm run dev"
          value={details.command}
          onChange={(event) => change({ command: event.target.value })}
        />
        <p className="text-muted mt-1 text-xs wrap-anywhere">
          Runs in {project.path} without a shell.
        </p>
      </div>
      <div className="flex gap-4">
        <TextField
          label="Directory in the project (optional)"
          spellCheck={false}
          placeholder="apps/web"
          value={details.workingSubdir}
          onChange={(event) => change({ workingSubdir: event.target.value })}
        />
        <TextField
          label="Port (optional)"
          inputMode="numeric"
          placeholder="3000"
          value={port}
          onChange={(event) => setPort(event.target.value)}
        />
      </div>
      <p className="text-muted -mt-4 text-xs">
        With a port, the service counts as running when it accepts connections there. Enter the port
        that the command uses. AgentDesk does not set it.
      </p>
      <VariablesField variables={details.env} onChange={(env) => change({ env })} />
      <TextField
        label="Environment file in the project (optional)"
        spellCheck={false}
        placeholder=".env.local"
        value={details.envFile ?? ''}
        onChange={(event) => change({ envFile: event.target.value })}
      />
      <CheckboxList
        legend="Needs these services to run first"
        empty={<span className="text-muted">There are no other services yet.</span>}
        items={others}
        chosen={new Set(details.dependsOn)}
        onChange={(chosen) => change({ dependsOn: [...chosen] })}
      >
        {({ name, projectId }) => (
          <span className="wrap-anywhere">
            {name}{' '}
            <span className="text-muted">
              in {projects.find(({ id }) => id === projectId)?.name ?? 'another project'}
            </span>
          </span>
        )}
      </CheckboxList>
      <div className="flex gap-4">
        <TextField
          label="Seconds to become ready"
          inputMode="numeric"
          value={startSeconds}
          onChange={(event) => setStartSeconds(event.target.value)}
        />
        <TextField
          label="Seconds to stop before it is killed"
          inputMode="numeric"
          value={stopSeconds}
          onChange={(event) => setStopSeconds(event.target.value)}
        />
      </div>
      {save.isError && (
        <div ref={scrollIntoView}>
          <ErrorNotice title="The service was not saved" error={save.error} />
        </div>
      )}
      {serviceId !== null && (
        <p className="text-muted">Changes apply when the service is started the next time.</p>
      )}
      <div className="flex gap-2">
        <Button type="submit" variant="primary" busy={save.isPending}>
          {serviceId === null ? 'Create service' : 'Save'}
        </Button>
        <ButtonLink
          to={`/projects/${project.id}${serviceId === null ? '' : `/services/${serviceId}`}`}
        >
          Cancel
        </ButtonLink>
      </div>
    </form>
  );
}

/** Returns 0 for anything else than a number up to `max`. Rust refuses 0 and explains the limits. */
function toInteger(text: string, max: number): number {
  const number = /^\d{1,9}$/.test(text.trim()) ? Number(text) : 0;
  return number <= max ? number : 0;
}

import { useRef, useState } from 'react';
import { useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { Confirmation } from '../../components/Confirmation';
import { combineQueries, LoadState } from '../../components/LoadState';
import { NotFoundScreen } from '../../components/NotFoundScreen';
import { Screen } from '../../components/Screen';
import type { Service } from '../../types/generated/Service';
import { LogViewer } from './LogViewer';
import { ServiceControls } from './ServiceControls';
import { ServiceMessages } from './ServiceMessages';
import { ServiceStatusText } from './ServiceStatusText';
import {
  isActive,
  useDeleteService,
  useServiceAction,
  useServices,
  useServiceStatuses,
} from './useServices';

export function ServiceScreen() {
  const { projectId, serviceId } = useParams();
  const services = useServices();
  const service = services.data?.find(({ id }) => id === serviceId);

  if (service) return <Details service={service} />;
  if (services.data && !services.error) {
    return (
      <NotFoundScreen
        what="service"
        backTo={`/projects/${projectId}`}
        backLabel="Show the project"
      />
    );
  }
  return (
    <Screen title="Service">
      <LoadState title="The service could not be loaded" {...combineQueries(services)} />
    </Screen>
  );
}

function Details({ service }: { service: Service }) {
  const [confirming, setConfirming] = useState(false);
  const deleteButton = useRef<HTMLButtonElement>(null);
  const navigate = useNavigate();
  const { statusOf, error, retry } = useServiceStatuses();
  const status = statusOf(service.id);
  const action = useServiceAction(service.id);
  const projectPath = `/projects/${service.projectId}`;
  const remove = useDeleteService(() => void navigate(projectPath, { replace: true }));

  return (
    <Screen
      title={service.name}
      fill
      actions={
        <div className="flex gap-2">
          <ButtonLink to={projectPath}>Project</ButtonLink>
          <ButtonLink to={`${projectPath}/services/${service.id}/edit`}>Edit</ButtonLink>
          <Button
            ref={deleteButton}
            // A running service cannot be deleted.
            busy={status !== undefined && isActive(status.state)}
            onClick={() => setConfirming(true)}
          >
            Delete
          </Button>
        </div>
      }
    >
      {confirming && (
        <div className="border-line bg-panel rounded-md border p-4">
          <Confirmation
            confirmLabel="Delete service"
            errorTitle="The service was not deleted"
            error={remove.error}
            busy={remove.isPending}
            onConfirm={() => remove.mutate(service.id)}
            onCancel={() => {
              setConfirming(false);
              remove.reset();
              deleteButton.current?.focus();
            }}
          >
            Delete the service {service.name} with its settings and saved output? This cannot be
            undone. The project’s files are not touched.
          </Confirmation>
        </div>
      )}
      <LoadState
        title="The state of the service could not be loaded"
        isLoading={false}
        error={error}
        retry={retry}
      />
      <div className="flex flex-col gap-2">
        <div className="flex items-center gap-4">
          <div className="min-w-0 flex-1">
            {/* Read out when it changes. */}
            <p role="status">
              <ServiceStatusText status={status} />
            </p>
            <p className="text-muted font-mono text-[13px] break-all select-text">
              {service.command}
            </p>
          </div>
          <ServiceControls
            status={status}
            isPending={action.isPending}
            onAction={(name) => action.mutate(name)}
          />
        </div>
        <ServiceMessages status={status} error={action.error} />
      </div>
      <LogViewer serviceId={service.id} />
    </Screen>
  );
}

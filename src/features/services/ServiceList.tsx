import { Link } from 'react-router';

import { LoadState } from '../../components/LoadState';
import type { Service } from '../../types/generated/Service';
import type { ServiceStatus } from '../../types/generated/ServiceStatus';
import { ServiceControls } from './ServiceControls';
import { ServiceMessages } from './ServiceMessages';
import { ServiceStatusText } from './ServiceStatusText';
import { useServiceAction, useServiceStatuses } from './useServices';

interface Props {
  services: Service[];
  /** Shown with each service if the list has services of several projects. */
  projectNames?: ReadonlyMap<string, string>;
}

export function ServiceList({ services, projectNames }: Props) {
  const { statusOf, error, retry } = useServiceStatuses();
  return (
    <>
      <LoadState
        title="The state of the services could not be loaded"
        isLoading={false}
        error={error}
        retry={retry}
      />
      <ul
        aria-label="Services"
        className="border-line bg-panel divide-line divide-y rounded-md border"
      >
        {services.map((service) => (
          <ServiceItem
            key={service.id}
            service={service}
            projectName={projectNames?.get(service.projectId)}
            status={statusOf(service.id)}
          />
        ))}
      </ul>
    </>
  );
}

interface ItemProps {
  service: Service;
  projectName: string | undefined;
  status: ServiceStatus | undefined;
}

function ServiceItem({ service, projectName, status }: ItemProps) {
  const action = useServiceAction(service.id);
  return (
    <li aria-label={service.name} className="flex flex-col gap-2 px-4 py-3">
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <Link
              to={`/projects/${service.projectId}/services/${service.id}`}
              draggable={false}
              className="font-medium wrap-anywhere hover:underline"
            >
              {service.name}
            </Link>
            {projectName && <span className="text-muted wrap-anywhere">{projectName}</span>}
            <ServiceStatusText status={status} />
          </div>
          <p className="text-muted mt-0.5 font-mono text-[13px] break-all select-text">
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
    </li>
  );
}

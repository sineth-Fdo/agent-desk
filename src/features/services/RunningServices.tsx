import { Link } from 'react-router';

import { ServiceStatusText } from './ServiceStatusText';
import { isActive, useServices, useServiceStatuses } from './useServices';

/** The services that need attention or use resources right now, for the dashboard. */
export function RunningServices() {
  const services = useServices();
  const statuses = useServiceStatuses();
  if (services.isPending) return null;

  const shown = (services.data ?? []).flatMap((service) => {
    const status = statuses.statusOf(service.id);
    return status && (isActive(status.state) || status.state === 'failed')
      ? [{ ...service, status }]
      : [];
  });
  return (
    <section aria-labelledby="services-heading">
      <h2 id="services-heading" className="mb-2 font-medium">
        Services
      </h2>
      {(services.error ?? statuses.error) ? (
        <p className="text-danger">The services could not be loaded.</p>
      ) : shown.length === 0 ? (
        <p className="text-muted">None are running.</p>
      ) : (
        <ul aria-label="Running services" className="flex flex-col gap-1">
          {shown.map(({ id, projectId, name, status }) => (
            <li key={id} className="flex items-center gap-3">
              <Link
                to={`/projects/${projectId}/services/${id}`}
                draggable={false}
                className="wrap-anywhere hover:underline"
              >
                {name}
              </Link>
              <ServiceStatusText status={status} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

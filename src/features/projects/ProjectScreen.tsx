import { useParams } from 'react-router';

import { ButtonLink } from '../../components/Button';
import { combineQueries, LoadState } from '../../components/LoadState';
import { NotFoundScreen } from '../../components/NotFoundScreen';
import { Screen } from '../../components/Screen';
import { ProjectSessions } from '../agents/ProjectSessions';
import { TrustSection } from '../agents/TrustSection';
import { ServiceList } from '../services/ServiceList';
import { useServices } from '../services/useServices';
import { ProjectInfo } from './ProjectInfo';
import { useProjects } from './useProjects';

export function ProjectScreen() {
  const { projectId } = useParams();
  const projects = useProjects();
  const services = useServices();
  const project = projects.data?.find(({ id }) => id === projectId);
  const own = services.data?.filter((service) => service.projectId === projectId);

  // After a failed refresh the list can be out of date, so it does not prove anything.
  if (projects.data && !projects.error && !project) {
    return <NotFoundScreen what="project" backTo="/projects" backLabel="Show all projects" />;
  }
  return (
    <Screen
      title={project?.name ?? 'Project'}
      actions={
        project && (
          <ButtonLink variant="primary" to={`/projects/${project.id}/services/new`}>
            New service
          </ButtonLink>
        )
      }
    >
      <LoadState title="The project could not be loaded" {...combineQueries(projects, services)} />
      {project && <ProjectInfo project={project} />}
      {project && own && (
        <section aria-labelledby="project-services">
          <h2 id="project-services" className="mb-2 font-medium">
            Services
          </h2>
          {own.length === 0 ? (
            <p className="text-muted max-w-prose">
              No services yet. A service is a command that keeps running while you work, such as a
              dev server. AgentDesk starts and stops it and shows its output.
            </p>
          ) : (
            <ServiceList services={own} />
          )}
        </section>
      )}
      {project && (
        <>
          <ProjectSessions projects={[project]} />
          <TrustSection projectId={project.id} />
        </>
      )}
    </Screen>
  );
}

import { Link } from 'react-router';

import { useProjects } from '../projects/useProjects';

export function ProjectsSummary() {
  const projects = useProjects();
  if (projects.isPending) return null;

  const isEmpty = projects.data?.length === 0;
  return (
    <section aria-labelledby="projects-heading">
      <h2 id="projects-heading" className="mb-2 font-medium">
        Projects
      </h2>
      <p>
        {projects.data ? (
          <Counts
            total={projects.data.length}
            unavailable={projects.data.filter(({ status }) => status !== 'available').length}
          />
        ) : (
          <span className="text-danger">The projects could not be loaded.</span>
        )}{' '}
        <Link to="/projects" draggable={false} className="text-accent underline">
          {isEmpty ? 'Add a project' : 'Show projects'}
        </Link>
      </p>
    </section>
  );
}

function Counts({ total, unavailable }: { total: number; unavailable: number }) {
  if (total === 0) return 'None registered yet.';
  return (
    <>
      {total} registered.
      {unavailable > 0 && <span className="text-danger"> {unavailable} not available.</span>}
    </>
  );
}

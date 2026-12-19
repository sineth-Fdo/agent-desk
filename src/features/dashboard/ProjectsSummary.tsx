import { Link } from 'react-router';

import { useProjects } from '../projects/useProjects';

export function ProjectsSummary() {
  const projects = useProjects();
  // A database problem is already explained below. Other failures are shown on the Projects screen.
  if (!projects.data) return null;

  const count = projects.data.length;
  const unavailable = projects.data.filter((project) => project.status !== 'available').length;
  return (
    <section aria-labelledby="projects-heading">
      <h2 id="projects-heading" className="mb-2 font-medium">
        Projects
      </h2>
      <p>
        {count === 0 ? 'None registered yet.' : `${count} registered.`}{' '}
        {unavailable > 0 && <span className="text-danger">{unavailable} not available. </span>}
        <Link to="/projects" draggable={false} className="text-accent underline">
          {count === 0 ? 'Add a project' : 'Show projects'}
        </Link>
      </p>
    </section>
  );
}

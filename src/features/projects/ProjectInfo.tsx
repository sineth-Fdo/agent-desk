import { Link } from 'react-router';

import type { Project } from '../../types/generated/Project';

interface Props {
  project: Project;
  /** Makes the name open the project's screen. */
  link?: boolean;
}

/** A project's name, location and current state. */
export function ProjectInfo({ project, link = false }: Props) {
  return (
    <div className="min-w-0 flex-1">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        {link ? (
          <Link
            to={`/projects/${project.id}`}
            draggable={false}
            className="font-medium wrap-anywhere hover:underline"
          >
            {project.name}
          </Link>
        ) : (
          <span className="font-medium wrap-anywhere">{project.name}</span>
        )}
        <Status project={project} />
        {project.technologies.length > 0 && (
          <span className="text-muted text-xs">{project.technologies.join(', ')}</span>
        )}
      </div>
      <p className="text-muted mt-0.5 font-mono text-[13px] break-all select-text">
        {project.path}
      </p>
    </div>
  );
}

function Status({ project }: { project: Project }) {
  if (project.status === 'missing') {
    return <span className="text-danger text-xs">Directory not found</span>;
  }
  if (project.status === 'inaccessible') {
    return <span className="text-danger text-xs">Directory cannot be read</span>;
  }
  if (project.gitRoot === null) {
    return <span className="text-muted text-xs">No Git repository</span>;
  }
  return (
    <span className="text-accent text-xs wrap-anywhere">
      {project.gitRoot === project.path ? 'Git' : `Part of Git repository ${project.gitRoot}`}
    </span>
  );
}

import { ButtonLink } from '../../components/Button';
import { combineQueries, LoadState } from '../../components/LoadState';
import type { Project } from '../../types/generated/Project';
import { SessionList } from './SessionList';
import { useSessions } from './useSessions';

/** The sessions in one or more projects. */
export function ProjectSessions({ projects }: { projects: Project[] }) {
  const sessions = useSessions();
  const names = new Map(projects.map(({ id, name }) => [id, name]));
  const own = sessions.data?.filter(({ projectId }) => names.has(projectId));
  const [first] = projects;
  if (!first) return null;
  return (
    <section aria-labelledby="project-sessions">
      <div className="mb-2 flex items-center justify-between gap-4">
        <h2 id="project-sessions" className="font-medium">
          Agent sessions
        </h2>
        <ButtonLink to={`/agents/sessions/new?project=${first.id}`}>New session</ButtonLink>
      </div>
      <LoadState title="The sessions could not be loaded" {...combineQueries(sessions)} />
      {own?.length === 0 && <p className="text-muted">No sessions yet.</p>}
      {own && own.length > 0 && (
        <SessionList sessions={own} {...(projects.length > 1 && { projectNames: names })} />
      )}
    </section>
  );
}

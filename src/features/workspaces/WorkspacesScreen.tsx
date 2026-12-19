import { Link } from 'react-router';

import { ButtonLink } from '../../components/Button';
import { Screen } from '../../components/Screen';
import { LoadState } from './LoadState';
import { useWorkspaceData } from './useWorkspaces';

export function WorkspacesScreen() {
  const state = useWorkspaceData();
  const workspaces = state.data?.workspaces ?? [];

  return (
    <Screen
      title="Workspaces"
      actions={
        <ButtonLink variant="primary" to="/workspaces/new">
          New workspace
        </ButtonLink>
      }
    >
      <LoadState {...state} />
      {state.data && workspaces.length === 0 && (
        <p className="text-muted max-w-prose">
          No workspaces yet. A workspace groups the projects you work on together, such as a
          frontend and its backend.
        </p>
      )}
      {workspaces.length > 0 && (
        <ul
          aria-label="Workspaces"
          className="border-line bg-panel divide-line divide-y rounded-md border"
        >
          {workspaces.map(({ id, name, projects }) => {
            const unavailable = projects.filter(({ status }) => status !== 'available').length;
            return (
              <li key={id}>
                <Link
                  to={`/workspaces/${id}`}
                  draggable={false}
                  className="hover:bg-raised block px-4 py-3"
                >
                  <span className="font-medium wrap-anywhere">{name}</span>
                  <span className="text-muted mt-0.5 block wrap-anywhere">
                    {projects.map((project) => project.name).join(', ') || 'No projects'}
                  </span>
                  {unavailable > 0 && (
                    <span className="text-danger text-xs">
                      {unavailable} of {projects.length} not available
                    </span>
                  )}
                </Link>
              </li>
            );
          })}
        </ul>
      )}
    </Screen>
  );
}

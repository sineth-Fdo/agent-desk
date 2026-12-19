import { useRef } from 'react';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Screen } from '../../components/Screen';
import { ProjectItem } from './ProjectItem';
import { useAddProject, useProjects } from './useProjects';

export function ProjectsScreen() {
  const projects = useProjects();
  const add = useAddProject();
  const addButton = useRef<HTMLButtonElement>(null);

  return (
    <Screen
      title="Projects"
      actions={
        <Button
          ref={addButton}
          variant="primary"
          busy={add.isPending}
          onClick={() => add.mutate(undefined)}
        >
          Add project
        </Button>
      }
    >
      {add.isError && <ErrorNotice title="The project was not added" error={add.error} />}
      {projects.isPending && <p className="text-muted">Loading projects…</p>}
      {projects.isError && (
        <ErrorNotice
          title="Projects could not be loaded"
          error={projects.error}
          onRetry={() => void projects.refetch()}
        />
      )}
      {projects.data?.length === 0 && (
        <p className="text-muted max-w-prose">
          No projects yet. Add a directory that is already on this computer. AgentDesk works with it
          where it is and never moves or copies it.
        </p>
      )}
      {projects.data && projects.data.length > 0 && (
        <ul
          aria-label="Registered projects"
          className="border-line bg-panel divide-line divide-y rounded-md border"
        >
          {projects.data.map((project) => (
            <ProjectItem
              key={project.id}
              project={project}
              // The focused button disappears with the project.
              onRemoved={() => addButton.current?.focus()}
            />
          ))}
        </ul>
      )}
    </Screen>
  );
}

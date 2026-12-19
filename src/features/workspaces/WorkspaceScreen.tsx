import { useRef, useState, type ReactNode } from 'react';
import { useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { Confirmation } from '../../components/Confirmation';
import { LoadState } from '../../components/LoadState';
import { Screen } from '../../components/Screen';
import { ProjectSessions } from '../agents/ProjectSessions';
import { ProjectInfo } from '../projects/ProjectInfo';
import { UnknownWorkspace } from './UnknownWorkspace';
import { WorkspaceServices } from './WorkspaceServices';
import { useDeleteWorkspace, useWorkspaceData, type WorkspaceWithProjects } from './useWorkspaces';

export function WorkspaceScreen() {
  const { id } = useParams();
  const { data, loading } = useWorkspaceData();
  const workspace = data?.workspaces.find((candidate) => candidate.id === id);

  const loadState = <LoadState title="Workspaces could not be loaded" {...loading} />;
  if (workspace) return <Details workspace={workspace} loadState={loadState} />;
  // After a failed refresh the list can be out of date, so it does not prove anything.
  if (data && !loading.error) return <UnknownWorkspace />;
  return <Screen title="Workspace">{loadState}</Screen>;
}

interface DetailsProps {
  workspace: WorkspaceWithProjects;
  loadState: ReactNode;
}

function Details({ workspace, loadState }: DetailsProps) {
  const [confirming, setConfirming] = useState(false);
  const deleteButton = useRef<HTMLButtonElement>(null);
  const navigate = useNavigate();
  const remove = useDeleteWorkspace(() => void navigate('/workspaces', { replace: true }));

  return (
    <Screen
      title={workspace.name}
      actions={
        <div className="flex gap-2">
          <ButtonLink to={`/workspaces/${workspace.id}/edit`}>Edit</ButtonLink>
          <Button ref={deleteButton} onClick={() => setConfirming(true)}>
            Delete
          </Button>
        </div>
      }
    >
      {loadState}
      {confirming && (
        <div className="border-line bg-panel rounded-md border p-4">
          <Confirmation
            confirmLabel="Delete workspace"
            errorTitle="The workspace was not deleted"
            error={remove.error}
            busy={remove.isPending}
            onConfirm={() => remove.mutate(workspace.id)}
            onCancel={() => {
              setConfirming(false);
              remove.reset();
              deleteButton.current?.focus();
            }}
          >
            Delete the workspace {workspace.name}? This cannot be undone. Its projects stay
            registered, and their files are not touched.
          </Confirmation>
        </div>
      )}
      {workspace.description && (
        <p className="max-w-prose wrap-anywhere whitespace-pre-wrap select-text">
          {workspace.description}
        </p>
      )}
      <WorkspaceServices workspace={workspace} />
      <ProjectSessions projects={workspace.projects} />
      <section aria-labelledby="workspace-projects">
        <h2 id="workspace-projects" className="mb-2 font-medium">
          Projects
        </h2>
        {workspace.projects.length === 0 ? (
          <p className="text-muted">No projects. Edit the workspace to add some.</p>
        ) : (
          <ul className="border-line bg-panel divide-line divide-y rounded-md border">
            {workspace.projects.map((project) => (
              <li key={project.id} className="px-4 py-3">
                <ProjectInfo project={project} link />
              </li>
            ))}
          </ul>
        )}
      </section>
    </Screen>
  );
}

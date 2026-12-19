import { useState, type SyntheticEvent } from 'react';
import { Link, useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { TextArea, TextField } from '../../components/fields';
import { Screen } from '../../components/Screen';
import type { Project } from '../../types/generated/Project';
import type { Workspace } from '../../types/generated/Workspace';
import { ProjectInfo } from '../projects/ProjectInfo';
import { LoadState } from './LoadState';
import { UnknownWorkspace } from './UnknownWorkspace';
import { useSaveWorkspace, useWorkspaceData } from './useWorkspaces';

/** Creates a workspace, or edits the one whose ID is in the URL. */
export function WorkspaceFormScreen() {
  const { id } = useParams();
  const state = useWorkspaceData();
  const workspace = state.data?.workspaces.find((candidate) => candidate.id === id);

  const isNew = id === undefined;

  // After a failed refresh the list can be out of date, so it does not prove anything.
  if (!isNew && state.data && !state.error && !workspace) return <UnknownWorkspace />;
  return (
    <Screen title={isNew ? 'New workspace' : 'Edit workspace'}>
      <LoadState {...state} />
      {state.data && (isNew || workspace) && (
        <WorkspaceForm workspace={workspace} projects={state.data.projects} />
      )}
    </Screen>
  );
}

/** With many projects, the end of the form is out of sight when Enter is pressed in the name. */
const scrollIntoView = (element: HTMLElement | null) =>
  element?.scrollIntoView({ block: 'nearest' });

interface Props {
  workspace: Workspace | undefined;
  projects: Project[];
}

function WorkspaceForm({ workspace, projects }: Props) {
  const [name, setName] = useState(workspace?.name ?? '');
  const [description, setDescription] = useState(workspace?.description ?? '');
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set(workspace?.projectIds));
  const save = useSaveWorkspace();
  const navigate = useNavigate();

  const toggle = (id: string) =>
    setChosen((previous) => {
      const next = new Set(previous);
      if (!next.delete(id)) next.add(id);
      return next;
    });

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    const projectIds = projects.map(({ id }) => id).filter((id) => chosen.has(id));
    save.mutate(
      { id: workspace?.id ?? null, details: { name, description, projectIds } },
      { onSuccess: (id) => void navigate(`/workspaces/${id}`, { replace: true }) },
    );
  };

  return (
    <form onSubmit={submit} className="flex max-w-3xl flex-col gap-5">
      <TextField
        label="Name"
        autoFocus
        value={name}
        onChange={(event) => setName(event.target.value)}
      />
      <TextArea
        label="Description (optional)"
        value={description}
        onChange={(event) => setDescription(event.target.value)}
      />
      <fieldset className="min-w-0">
        <legend className="text-muted mb-1 text-xs">Projects</legend>
        {projects.length === 0 ? (
          <p>
            No projects are registered yet.{' '}
            <Link to="/projects" draggable={false} className="text-accent underline">
              Add a project
            </Link>
          </p>
        ) : (
          <ul className="border-line bg-panel divide-line divide-y rounded-md border">
            {projects.map((project) => (
              <li key={project.id}>
                <label className="hover:bg-raised flex cursor-pointer items-center gap-4 px-4 py-3">
                  <input
                    type="checkbox"
                    className="accent-accent size-4 shrink-0"
                    checked={chosen.has(project.id)}
                    onChange={() => toggle(project.id)}
                  />
                  <ProjectInfo project={project} />
                </label>
              </li>
            ))}
          </ul>
        )}
      </fieldset>
      {save.isError && (
        <div ref={scrollIntoView}>
          <ErrorNotice title="The workspace was not saved" error={save.error} />
        </div>
      )}
      <div className="flex gap-2">
        <Button type="submit" variant="primary" busy={save.isPending}>
          {workspace ? 'Save' : 'Create workspace'}
        </Button>
        <ButtonLink to={workspace ? `/workspaces/${workspace.id}` : '/workspaces'}>Cancel</ButtonLink>
      </div>
    </form>
  );
}

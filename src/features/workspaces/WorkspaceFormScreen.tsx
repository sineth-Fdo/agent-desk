import { useState, type SyntheticEvent } from 'react';
import { Link, useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { CheckboxList, scrollIntoView, TextArea, TextField } from '../../components/fields';
import { LoadState } from '../../components/LoadState';
import { Screen } from '../../components/Screen';
import type { Project } from '../../types/generated/Project';
import type { Workspace } from '../../types/generated/Workspace';
import { ProjectInfo } from '../projects/ProjectInfo';
import { UnknownWorkspace } from './UnknownWorkspace';
import { useSaveWorkspace, useWorkspaceData } from './useWorkspaces';

/** Creates a workspace, or edits the one whose ID is in the URL. */
export function WorkspaceFormScreen() {
  const { id } = useParams();
  const { data, loading } = useWorkspaceData();
  const workspace = data?.workspaces.find((candidate) => candidate.id === id);

  const isNew = id === undefined;

  // After a failed refresh the list can be out of date, so it does not prove anything.
  if (!isNew && data && !loading.error && !workspace) return <UnknownWorkspace />;
  return (
    <Screen title={isNew ? 'New workspace' : 'Edit workspace'}>
      <LoadState title="Workspaces could not be loaded" {...loading} />
      {data && (isNew || workspace) && (
        <WorkspaceForm workspace={workspace} projects={data.projects} />
      )}
    </Screen>
  );
}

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
      <CheckboxList
        legend="Projects"
        empty={
          <>
            No projects are registered yet.{' '}
            <Link to="/projects" draggable={false} className="text-accent underline">
              Add a project
            </Link>
          </>
        }
        items={projects}
        chosen={chosen}
        onChange={setChosen}
      >
        {(project) => <ProjectInfo project={project} />}
      </CheckboxList>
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

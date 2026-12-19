import { useRef, useState, type SyntheticEvent } from 'react';
import { useNavigate, useParams } from 'react-router';

import { Button, ButtonLink } from '../../components/Button';
import { Confirmation } from '../../components/Confirmation';
import { ErrorNotice } from '../../components/ErrorNotice';
import { CheckboxList, scrollIntoView, TextField } from '../../components/fields';
import { combineQueries, LoadState } from '../../components/LoadState';
import { NotFoundScreen } from '../../components/NotFoundScreen';
import { Screen } from '../../components/Screen';
import type { Profile } from '../../types/generated/Profile';
import { useServices } from '../services/useServices';
import { UnknownWorkspace } from './UnknownWorkspace';
import { useDeleteProfile, useProfiles, useSaveProfile } from './useProfiles';
import { useWorkspaceData, type WorkspaceWithProjects } from './useWorkspaces';

interface ServiceChoice {
  id: string;
  name: string;
  projectName: string;
}

/** Creates a profile, or edits the one whose ID is in the URL. */
export function ProfileFormScreen() {
  const { id: workspaceId, profileId } = useParams();
  const { data, loading } = useWorkspaceData();
  const services = useServices();
  const profiles = useProfiles();
  const others = combineQueries(services, profiles);
  const workspace = data?.workspaces.find(({ id }) => id === workspaceId);
  const profile = profiles.data?.find(({ id }) => id === profileId);
  const isNew = profileId === undefined;

  // After a failed refresh the lists can be out of date, so they do not prove anything.
  if (data && !loading.error && !workspace) return <UnknownWorkspace />;
  if (workspace && profiles.data && !profiles.error && !isNew && !profile) {
    return (
      <NotFoundScreen
        what="profile"
        backTo={`/workspaces/${workspace.id}`}
        backLabel="Show the workspace"
      />
    );
  }
  return (
    <Screen title={isNew ? 'New profile' : 'Edit profile'}>
      <LoadState
        title="The profile could not be loaded"
        isLoading={loading.isLoading || others.isLoading}
        error={loading.error ?? others.error}
        retry={() => {
          loading.retry();
          others.retry();
        }}
      />
      {workspace && services.data && profiles.data && (isNew || profile) && (
        <ProfileForm
          workspace={workspace}
          profile={profile}
          choices={services.data.flatMap(({ id, name, projectId }) => {
            const project = workspace.projects.find((project) => project.id === projectId);
            return project ? [{ id, name, projectName: project.name }] : [];
          })}
        />
      )}
    </Screen>
  );
}

interface Props {
  workspace: WorkspaceWithProjects;
  profile: Profile | undefined;
  choices: ServiceChoice[];
}

function ProfileForm({ workspace, profile, choices }: Props) {
  const [name, setName] = useState(profile?.name ?? '');
  const [isDefault, setIsDefault] = useState(profile?.isDefault ?? false);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set(profile?.serviceIds));
  const [confirming, setConfirming] = useState(false);
  const deleteButton = useRef<HTMLButtonElement>(null);
  const navigate = useNavigate();
  const backTo = `/workspaces/${workspace.id}`;
  const save = useSaveProfile(workspace.id);
  const remove = useDeleteProfile(() => void navigate(backTo, { replace: true }));

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    const serviceIds = choices.map(({ id }) => id).filter((id) => chosen.has(id));
    save.mutate(
      { id: profile?.id ?? null, details: { name, isDefault, serviceIds } },
      { onSuccess: () => void navigate(backTo, { replace: true }) },
    );
  };

  return (
    <>
      <form onSubmit={submit} className="flex max-w-3xl flex-col gap-5">
        <p className="text-muted">
          A profile is a selection of services in {workspace.name} that you start together. Services
          they depend on are started too.
        </p>
        <TextField
          label="Name"
          autoFocus
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <CheckboxList
          legend="Services"
          empty="The projects of this workspace have no services yet."
          items={choices}
          chosen={chosen}
          onChange={setChosen}
        >
          {({ name, projectName }) => (
            <span className="wrap-anywhere">
              {name} <span className="text-muted">in {projectName}</span>
            </span>
          )}
        </CheckboxList>
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            className="accent-accent size-4"
            checked={isDefault}
            onChange={(event) => setIsDefault(event.target.checked)}
          />
          Select this profile when the workspace is opened
        </label>
        {save.isError && (
          <div ref={scrollIntoView}>
            <ErrorNotice title="The profile was not saved" error={save.error} />
          </div>
        )}
        <div className="flex gap-2">
          <Button type="submit" variant="primary" busy={save.isPending}>
            {profile ? 'Save' : 'Create profile'}
          </Button>
          <ButtonLink to={backTo}>Cancel</ButtonLink>
          <span className="flex-1" />
          {profile && (
            <Button ref={deleteButton} onClick={() => setConfirming(true)}>
              Delete
            </Button>
          )}
        </div>
      </form>
      {profile && confirming && (
        <Confirmation
          confirmLabel="Delete profile"
          errorTitle="The profile was not deleted"
          error={remove.error}
          busy={remove.isPending}
          onConfirm={() => remove.mutate(profile.id)}
          onCancel={() => {
            setConfirming(false);
            remove.reset();
            deleteButton.current?.focus();
          }}
        >
          Delete the profile {profile.name}? Its services stay.
        </Confirmation>
      )}
    </>
  );
}

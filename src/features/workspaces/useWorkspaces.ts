import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { combineQueries } from '../../components/LoadState';
import { queryKeys, reloadSetup } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';
import type { Project } from '../../types/generated/Project';
import type { Workspace } from '../../types/generated/Workspace';
import type { WorkspaceDetails } from '../../types/generated/WorkspaceDetails';
import { useProjects } from '../projects/useProjects';

export interface WorkspaceWithProjects extends Workspace {
  projects: Project[];
}

interface WorkspaceData {
  workspaces: WorkspaceWithProjects[];
  /** Every registered project, including those in no workspace. */
  projects: Project[];
}

export function useWorkspaceData() {
  const workspaces = useQuery({ queryKey: queryKeys.workspaces, queryFn: ipc.listWorkspaces });
  const projects = useProjects();

  let data: WorkspaceData | undefined;
  if (workspaces.data && projects.data) {
    const all = projects.data;
    data = {
      projects: all,
      workspaces: workspaces.data.map((workspace) => ({
        ...workspace,
        projects: all.filter(({ id }) => workspace.projectIds.includes(id)),
      })),
    };
  }
  return { data, loading: combineQueries(workspaces, projects) };
}

/** Creates a workspace if `id` is null. Resolves to the workspace's ID. */
export function useSaveWorkspace() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, details }: { id: string | null; details: WorkspaceDetails }) => {
      if (id === null) return ipc.createWorkspace(details);
      await ipc.updateWorkspace(id, details);
      return id;
    },
    onSettled: () => reloadSetup(client),
  });
}

/** `onDeleted` runs before the workspace disappears from the list. */
export function useDeleteWorkspace(onDeleted: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => ipc.deleteWorkspace(id),
    onSuccess: onDeleted,
    onSettled: () => reloadSetup(client),
  });
}

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { queryKeys } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';

export function useProjects() {
  return useQuery({
    queryKey: queryKeys.projects,
    queryFn: ipc.listProjects,
    // Directories change outside AgentDesk, so look again whenever the user comes back.
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}

function useProjectMutation<Input, Output>(
  mutationFn: (input: Input) => Promise<Output>,
  onSuccess?: () => void,
) {
  const client = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess,
    // Also after a failure: the project may have been removed in the meantime. Workspaces contain
    // only registered projects, so they change too.
    onSettled: () =>
      Promise.all([
        client.invalidateQueries({ queryKey: queryKeys.projects }),
        client.invalidateQueries({ queryKey: queryKeys.workspaces }),
      ]),
  });
}

/** Asks for a directory and registers it. Does nothing if the user cancels. */
export function useAddProject() {
  return useProjectMutation(async () => {
    const path = await ipc.pickProjectDirectory();
    return path === null ? null : ipc.addProject(path);
  });
}

export function useRenameProject() {
  return useProjectMutation(({ id, name }: { id: string; name: string }) =>
    ipc.renameProject(id, name),
  );
}

/** `onRemoved` runs before the project disappears from the list. */
export function useRemoveProject(onRemoved: () => void) {
  return useProjectMutation((id: string) => ipc.removeProject(id), onRemoved);
}

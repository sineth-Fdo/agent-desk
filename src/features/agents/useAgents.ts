import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { queryKeys } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';
import type { AgentDetails } from '../../types/generated/AgentDetails';

export function useAgents() {
  return useQuery({ queryKey: queryKeys.agents, queryFn: ipc.listAgents });
}

/** Asked again when the window gets the focus, because the user signs in somewhere else. */
export function useRuntimeStatus() {
  return useQuery({
    queryKey: queryKeys.runtime,
    queryFn: ipc.runtimeStatus,
    refetchOnWindowFocus: 'always',
  });
}

/** Creates an agent if `id` is null. Resolves to the agent's ID. */
export function useSaveAgent() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, details }: { id: string | null; details: AgentDetails }) => {
      if (id === null) return ipc.createAgent(details);
      await ipc.updateAgent(id, details);
      return id;
    },
    // Sessions show the name of their agent.
    onSettled: () =>
      Promise.all([
        client.invalidateQueries({ queryKey: queryKeys.agents }),
        client.invalidateQueries({ queryKey: queryKeys.sessions }),
      ]),
  });
}

/** `onDeleted` runs before the agent disappears from the list. */
export function useDeleteAgent(onDeleted: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => ipc.deleteAgent(id),
    onSuccess: onDeleted,
    onSettled: () =>
      Promise.all([
        client.invalidateQueries({ queryKey: queryKeys.agents }),
        client.invalidateQueries({ queryKey: queryKeys.sessions }),
      ]),
  });
}

export function useTrust(projectId: string) {
  return useQuery({
    queryKey: [...queryKeys.trust, projectId],
    queryFn: () => ipc.getTrust(projectId),
    // The files can change at any time, and the decision depends on them.
    staleTime: 0,
  });
}

export function useSetTrust(projectId: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (trusted: boolean) => ipc.setTrust(projectId, trusted),
    onSettled: () => client.invalidateQueries({ queryKey: [...queryKeys.trust, projectId] }),
  });
}

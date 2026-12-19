import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { queryKeys, reloadSetup } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';
import type { ProfileDetails } from '../../types/generated/ProfileDetails';

export function useProfiles() {
  return useQuery({ queryKey: queryKeys.profiles, queryFn: ipc.listProfiles });
}

/** Creates a profile if `id` is null. */
export function useSaveProfile(workspaceId: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, details }: { id: string | null; details: ProfileDetails }) => {
      if (id === null) await ipc.createProfile(workspaceId, details);
      else await ipc.updateProfile(id, details);
    },
    onSettled: () => reloadSetup(client),
  });
}

/** `onDeleted` runs before the profile disappears from the list. */
export function useDeleteProfile(onDeleted: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => ipc.deleteProfile(id),
    onSuccess: onDeleted,
    onSettled: () => reloadSetup(client),
  });
}

/** `null` stands for all services. */
export function useStartWorkspace(workspaceId: string) {
  return useMutation({
    mutationFn: (profileId: string | null) => ipc.startWorkspace(workspaceId, profileId),
  });
}

export function useStopWorkspace(workspaceId: string) {
  return useMutation({ mutationFn: () => ipc.stopWorkspace(workspaceId) });
}

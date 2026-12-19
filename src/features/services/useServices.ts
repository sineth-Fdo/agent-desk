import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { createLiveStatuses } from '../../lib/liveStatuses';
import { queryKeys, reloadSetup } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';
import type { ServiceDetails } from '../../types/generated/ServiceDetails';
import type { ServiceState } from '../../types/generated/ServiceState';
import type { ServiceStatus } from '../../types/generated/ServiceStatus';

export const isActive = (state: ServiceState) => state !== 'stopped' && state !== 'failed';

export function useServices() {
  return useQuery({ queryKey: queryKeys.services, queryFn: ipc.listServices });
}

/** For the form. Not kept in memory afterwards, because variables can be secret. */
export function useServiceDetails(id: string | undefined) {
  return useQuery({
    queryKey: ['service-details', id],
    queryFn: () => ipc.getService(id ?? ''),
    enabled: id !== undefined,
    staleTime: 0,
    gcTime: 0,
  });
}

const statuses = createLiveStatuses<ServiceStatus>({
  queryKey: queryKeys.serviceStatuses,
  list: () => ipc.listServiceStatuses(),
  subscribe: (handler) => ipc.onServiceStatus(handler),
  idOf: (status) => status.serviceId,
  initial: (serviceId) => ({
    serviceId,
    state: 'stopped',
    version: 0,
    failure: null,
    ports: [],
    forced: false,
  }),
});

/** Returns a function that looks up the current status of a service. */
export const useServiceStatuses = statuses.useStatuses;

export const useServiceEvents = statuses.useEvents;

/** Creates a service if `id` is null. Resolves to the service's ID. */
export function useSaveService(projectId: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async ({ id, details }: { id: string | null; details: ServiceDetails }) => {
      if (id === null) return ipc.createService(projectId, details);
      await ipc.updateService(id, details);
      return id;
    },
    // The details contain variables.
    gcTime: 0,
    onSettled: () => reloadSetup(client),
  });
}

/** `onDeleted` runs before the service disappears from the list. */
export function useDeleteService(onDeleted: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => ipc.deleteService(id),
    onSuccess: onDeleted,
    onSettled: () => reloadSetup(client),
  });
}

export type ServiceAction = 'start' | 'stop' | 'force' | 'restart';

/** The result is visible in the service's status, so there is nothing to reload. */
export function useServiceAction(id: string) {
  return useMutation({
    mutationFn: (action: ServiceAction) => {
      switch (action) {
        case 'start':
          return ipc.startService(id);
        case 'restart':
          return ipc.restartService(id);
        case 'stop':
        case 'force':
          return ipc.stopService(id, action === 'force');
      }
    },
  });
}

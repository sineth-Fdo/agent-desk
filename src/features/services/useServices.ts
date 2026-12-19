import {
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from '@tanstack/react-query';
import { useEffect } from 'react';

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

/** Adds changes to the known statuses. A late message cannot replace a newer one. */
function merge(known: ServiceStatus[], changes: ServiceStatus[]): ServiceStatus[] {
  const latest = new Map(known.map((status) => [status.serviceId, status]));
  for (const change of changes) {
    const current = latest.get(change.serviceId);
    if (!current || change.version > current.version) latest.set(change.serviceId, change);
  }
  return [...latest.values()];
}

const knownStatuses = (client: QueryClient) =>
  client.getQueryData<ServiceStatus[]>(queryKeys.serviceStatuses) ?? [];

const statusQuery = (client: QueryClient) =>
  queryOptions({
    queryKey: queryKeys.serviceStatuses,
    // A change can be reported while the list is on its way.
    queryFn: async () => merge(await ipc.listServiceStatuses(), knownStatuses(client)),
    // Otherwise the list is dropped while no screen shows it. The next change would then be taken
    // for the whole list, and every other service would be shown as stopped.
    gcTime: Infinity,
  });

/** Returns a function that looks up the current status of a service. */
export function useServiceStatuses() {
  const client = useQueryClient();
  const statuses = useQuery(statusQuery(client));
  const byId = new Map(statuses.data?.map((status) => [status.serviceId, status]));
  return {
    error: statuses.error,
    retry: () => void statuses.refetch(),
    /** `undefined` while nothing is known yet. */
    statusOf: (id: string): ServiceStatus | undefined =>
      byId.get(id) ?? (statuses.data ? stoppedStatus(id) : undefined),
  };
}

/** Services that were not started in this session have no status of their own. */
const stoppedStatus = (serviceId: string): ServiceStatus => ({
  serviceId,
  state: 'stopped',
  version: 0,
  failure: null,
  ports: [],
  forced: false,
});

/** Keeps the statuses up to date. Used once, for the whole application. */
export function useServiceEvents() {
  const client = useQueryClient();
  useEffect(() => {
    const unsubscribe = ipc.onServiceStatus((status) => {
      client.setQueryData(queryKeys.serviceStatuses, merge(knownStatuses(client), [status]));
    });
    // Changes are only useful on top of the whole list.
    void client.prefetchQuery(statusQuery(client));
    return unsubscribe;
  }, [client]);
}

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
